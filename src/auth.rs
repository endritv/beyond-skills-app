use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::{
    Json, Router,
    extract::{FromRef, FromRequestParts, OptionalFromRequestParts, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use rand::{TryRng, rngs::SysRng};
use reqwest::Url;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::mail::ResetMailer;
use validation::{Body, Errors, Failure, field_error};

const SESSION_SECONDS: i64 = 60 * 60 * 24 * 7;
const RATE_WINDOW: Duration = Duration::from_secs(60);
const MAX_ATTEMPTS: u16 = 5;
const MAX_TOTAL_ATTEMPTS: u16 = 60;
const MAX_PASSWORD_BYTES: usize = 128 * 4;
const EXPECTED_ACCOUNT: &str = "x-switchyard-account";
const ACCOUNT_CHANGED: &str = "The signed-in account has changed. Refresh and try again.";

#[derive(Clone)]
pub struct Auth {
    pool: PgPool,
    origin: String,
    secure: bool,
    hashing: Arc<Semaphore>,
    attempts: Arc<Mutex<Attempts>>,
    recovery_requests: Arc<Mutex<Attempts>>,
    recovery_attempts: Arc<Mutex<Attempts>>,
    mailer: ResetMailer,
    dummy_hash: Arc<str>,
}

struct Attempts {
    start: Instant,
    total: u16,
    identities: HashMap<String, u16>,
}

impl Default for Attempts {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            total: 0,
            identities: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct User {
    pub id: Uuid,
    pub name: String,
    pub email: String,
}

#[derive(Debug)]
pub struct AuthError(StatusCode, &'static str);

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let body = if self.1 == ACCOUNT_CHANGED {
            serde_json::json!({"error": self.1, "code": "account_changed"})
        } else {
            serde_json::json!({"error": self.1})
        };
        (self.0, [(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
    }
}

fn unavailable() -> AuthError {
    AuthError(
        StatusCode::SERVICE_UNAVAILABLE,
        "Account service is unavailable.",
    )
}

fn invalid_credentials() -> AuthError {
    AuthError(StatusCode::UNAUTHORIZED, "Email or password is incorrect.")
}

fn account_changed() -> AuthError {
    AuthError(StatusCode::CONFLICT, ACCOUNT_CHANGED)
}

fn expected_account(headers: &HeaderMap) -> Result<Option<Uuid>, AuthError> {
    let mut values = headers.get_all(EXPECTED_ACCOUNT).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(account_changed());
    }
    value
        .to_str()
        .ok()
        .and_then(|value| Uuid::parse_str(value).ok())
        .map(Some)
        .ok_or_else(account_changed)
}

fn throttled() -> AuthError {
    AuthError(
        StatusCode::TOO_MANY_REQUESTS,
        "Try signing in again in a minute.",
    )
}

#[derive(Serialize)]
struct CurrentUser {
    user: Option<User>,
}

pub fn browser_origin(value: &str) -> Result<Url, String> {
    let url = Url::parse(value).map_err(|_| "Invalid browser origin".to_owned())?;
    let loopback = match url.host() {
        Some(url_host) => {
            let hostname = url_host.to_string();
            hostname == "localhost"
                || hostname
                    .trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        }
        None => false,
    };
    if !(url.scheme() == "https" || url.scheme() == "http" && loopback)
        || url.host().is_none()
        || url.path() != "/"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Browser origin must be an HTTPS origin or a loopback HTTP origin".into());
    }
    Ok(url)
}

impl Auth {
    pub fn new(pool: PgPool, origin: String) -> Result<Self, String> {
        Self::with_mailer(pool, origin, ResetMailer::from_env()?)
    }

    fn with_mailer(pool: PgPool, origin: String, mailer: ResetMailer) -> Result<Self, String> {
        let url = browser_origin(&origin)?;
        let dummy_hash = hash_password(b"Public fallback for unknown accounts")
            .map_err(|_| "Could not initialize account authentication".to_owned())?;
        Ok(Self {
            pool,
            origin: url.origin().ascii_serialization(),
            secure: url.scheme() == "https",
            hashing: Arc::new(Semaphore::new(4)),
            attempts: Arc::default(),
            recovery_requests: Arc::default(),
            recovery_attempts: Arc::default(),
            mailer,
            dummy_hash: dummy_hash.into(),
        })
    }

    fn charge_attempt(&self, email: &str) -> Result<(), AuthError> {
        charge(&self.attempts, email, MAX_ATTEMPTS)
    }

    async fn password_work<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T, AuthError> + Send + 'static,
    ) -> Result<T, AuthError> {
        let permit = self
            .hashing
            .clone()
            .try_acquire_owned()
            .map_err(|_| throttled())?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(|_| unavailable())?
    }

    fn cookie_name(&self) -> &'static str {
        if self.secure {
            "__Host-switchyard_session"
        } else {
            "switchyard_session"
        }
    }

    fn cookie(&self, token: &str, lifetime: i64) -> Result<HeaderValue, AuthError> {
        let secure = if self.secure { "; Secure" } else { "" };
        HeaderValue::from_str(&format!(
            "{}={token}; Path=/; Max-Age={lifetime}; HttpOnly; SameSite=Lax{secure}",
            self.cookie_name()
        ))
        .map_err(|_| unavailable())
    }

    fn session_digest(&self, headers: &HeaderMap) -> Option<Vec<u8>> {
        let mut cookies = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|header| header.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|cookie| cookie.trim().split_once('='))
            .filter_map(|(name, value)| (name == self.cookie_name()).then_some(value));
        let token = cookies.next()?;
        if cookies.next().is_some()
            || token.len() != 64
            || !token
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return None;
        }
        Some(Sha256::digest(token.as_bytes()).to_vec())
    }

    async fn user(&self, headers: &HeaderMap) -> Result<Option<User>, AuthError> {
        let Some(digest) = self.session_digest(headers) else {
            return Ok(None);
        };
        let account = sqlx::query_as::<_, (Uuid, String, String)>(
            "SELECT a.id, a.name, a.email FROM accounts a
             JOIN auth_sessions s ON s.account_id = a.id
             WHERE s.digest = $1 AND s.expires_at > now()",
        )
        .bind(digest)
        .fetch_optional(&self.pool)
        .await
        .map_err(|_| unavailable())?;
        Ok(account.map(|(id, name, email)| User { id, name, email }))
    }

    async fn start_session(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        headers: &HeaderMap,
        account_id: Uuid,
    ) -> Result<HeaderValue, AuthError> {
        if let Some(digest) = self.session_digest(headers) {
            sqlx::query("DELETE FROM auth_sessions WHERE digest = $1")
                .bind(digest)
                .execute(&mut **transaction)
                .await
                .map_err(|_| unavailable())?;
        }
        sqlx::query("DELETE FROM auth_sessions WHERE expires_at <= now()")
            .execute(&mut **transaction)
            .await
            .map_err(|_| unavailable())?;

        let token = random_token()?;
        let cookie = self.cookie(&token, SESSION_SECONDS)?;
        sqlx::query(
            "INSERT INTO auth_sessions (digest, account_id, expires_at)
             VALUES ($1, $2, now() + $3 * interval '1 second')",
        )
        .bind(Sha256::digest(token.as_bytes()).to_vec())
        .bind(account_id)
        .bind(SESSION_SECONDS)
        .execute(&mut **transaction)
        .await
        .map_err(|_| unavailable())?;
        Ok(cookie)
    }

    async fn start_verified_session(
        &self,
        headers: &HeaderMap,
        account_id: Uuid,
        email: &str,
        verified_hash: &str,
    ) -> Result<HeaderValue, AuthError> {
        let mut transaction = self.pool.begin().await.map_err(|_| unavailable())?;
        // An address or password change invalidates verification against the earlier credentials.
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM accounts WHERE id = $1 AND email = $2 AND password_hash = $3 FOR NO KEY UPDATE",
        )
        .bind(account_id)
        .bind(email)
        .bind(verified_hash)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|_| unavailable())?
        .ok_or_else(invalid_credentials)?;
        let cookie = self
            .start_session(&mut transaction, headers, account_id)
            .await?;
        transaction.commit().await.map_err(|_| unavailable())?;
        Ok(cookie)
    }
}

fn charge(window: &Mutex<Attempts>, identity: &str, limit: u16) -> Result<(), AuthError> {
    let mut attempts = window.lock().map_err(|_| unavailable())?;
    if attempts.start.elapsed() >= RATE_WINDOW {
        *attempts = Attempts::default();
    }
    if attempts.total >= MAX_TOTAL_ATTEMPTS {
        return Err(throttled());
    }
    let count = attempts.identities.entry(identity.to_owned()).or_default();
    if *count >= limit {
        return Err(throttled());
    }
    *count += 1;
    attempts.total += 1;
    Ok(())
}

fn random_token() -> Result<String, AuthError> {
    let mut bytes = [0u8; 32];
    SysRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| unavailable())?;
    Ok(hex_string(&bytes))
}

fn hex_string(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut encoded, "{byte:02x}").expect("writing to a String cannot fail");
    }
    encoded
}

impl<S> FromRequestParts<S> for User
where
    S: Send + Sync,
    Auth: FromRef<S>,
{
    type Rejection = AuthError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        <Self as OptionalFromRequestParts<S>>::from_request_parts(parts, state)
            .await?
            .ok_or(AuthError(StatusCode::UNAUTHORIZED, "Sign in to continue."))
    }
}

impl<S> OptionalFromRequestParts<S> for User
where
    S: Send + Sync,
    Auth: FromRef<S>,
{
    type Rejection = AuthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &S,
    ) -> Result<Option<Self>, Self::Rejection> {
        let user = Auth::from_ref(state).user(&parts.headers).await?;
        if let Some(expected) = expected_account(&parts.headers)?
            && user.as_ref().map(|user| user.id) != Some(expected)
        {
            return Err(account_changed());
        }
        Ok(user)
    }
}

pub fn router() -> Router<Auth> {
    Router::new()
        .route("/me", get(me).patch(settings::update))
        .route("/register", post(register))
        .route("/login", post(login))
        .route("/logout", post(logout))
        .route("/forgot-password", post(recovery::forgot))
        .route("/reset-password", post(recovery::reset))
}

pub async fn require_browser_mutation(
    State(auth): State<Auth>,
    request: Request,
    next: Next,
) -> Response {
    if !request.method().is_safe()
        && (!single_header(request.headers(), "x-switchyard-request", "1")
            || !single_header(request.headers(), "origin", &auth.origin))
    {
        return AuthError(StatusCode::FORBIDDEN, "Request origin was rejected.").into_response();
    }
    next.run(request).await
}

fn single_header(headers: &HeaderMap, name: &'static str, expected: &str) -> bool {
    let values = headers.get_all(name);
    let mut values = values.iter();
    values
        .next()
        .is_some_and(|value| value.as_bytes() == expected.as_bytes())
        && values.next().is_none()
}

fn normalize_email(email: &str) -> Option<String> {
    let email = email.trim();
    let (local, domain) = email.split_once('@')?;
    if email.len() > 254
        || local.is_empty()
        || local.len() > 64
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
        || !local
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&byte))
        || !domain.contains('.')
        || domain.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return None;
    }
    Some(email.to_ascii_lowercase())
}

fn hash_password(password: &[u8]) -> Result<String, AuthError> {
    Argon2::default()
        .hash_password(password)
        .map(|hash| hash.to_string())
        .map_err(|_| unavailable())
}

fn user_response(status: StatusCode, user: Option<User>, cookie: Option<HeaderValue>) -> Response {
    let mut response = (
        status,
        [(header::CACHE_CONTROL, "no-store")],
        Json(CurrentUser { user }),
    )
        .into_response();
    if let Some(cookie) = cookie {
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    response
}

async fn me(user: Option<User>) -> Response {
    user_response(StatusCode::OK, user, None)
}

async fn register(
    State(auth): State<Auth>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, Failure> {
    let fields = validation::read(body)?;
    let mut errors = Errors::default();
    let name = errors.name(&fields).to_owned();
    let email = errors.email(&fields);
    let password = errors.password(&fields, true).to_owned();
    errors.finish()?;
    auth.charge_attempt(&email)?;
    let password_hash = auth
        .password_work(move || hash_password(password.as_bytes()))
        .await?;

    let mut transaction = auth.pool.begin().await.map_err(|_| unavailable())?;
    let id = Uuid::new_v4();
    let inserted = sqlx::query(
        "INSERT INTO accounts (id, name, email, password_hash)
         VALUES ($1, $2, $3, $4) ON CONFLICT (email) DO NOTHING",
    )
    .bind(id)
    .bind(&name)
    .bind(&email)
    .bind(password_hash)
    .execute(&mut *transaction)
    .await
    .map_err(|_| unavailable())?;
    if inserted.rows_affected() == 0 {
        return Err(field_error(
            "email",
            "An account already uses this email address.",
        ));
    }
    let cookie = auth.start_session(&mut transaction, &headers, id).await?;
    transaction.commit().await.map_err(|_| unavailable())?;
    Ok(user_response(
        StatusCode::CREATED,
        Some(User { id, name, email }),
        Some(cookie),
    ))
}

async fn login(
    State(auth): State<Auth>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, Failure> {
    let fields = validation::read(body)?;
    let mut errors = Errors::default();
    let email = errors.email(&fields);
    let password = errors.password(&fields, false).to_owned();
    errors.finish()?;
    auth.charge_attempt(&email)?;
    let account = sqlx::query_as::<_, (Uuid, String, String)>(
        "SELECT id, name, password_hash FROM accounts WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&auth.pool)
    .await
    .map_err(|_| unavailable())?;
    let hash = account
        .as_ref()
        .map(|(_, _, hash)| Arc::<str>::from(hash.as_str()))
        .unwrap_or_else(|| auth.dummy_hash.clone());
    let valid = auth
        .password_work(move || {
            let hash = PasswordHash::new(&hash).map_err(|_| unavailable())?;
            Ok(Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok())
        })
        .await?;
    let Some((id, name, verified_hash)) = account.filter(|_| valid) else {
        return Err(invalid_credentials().into());
    };

    let cookie = auth
        .start_verified_session(&headers, id, &email, &verified_hash)
        .await?;
    Ok(user_response(
        StatusCode::OK,
        Some(User { id, name, email }),
        Some(cookie),
    ))
}

async fn logout(State(auth): State<Auth>, headers: HeaderMap) -> Result<Response, AuthError> {
    let expected = expected_account(&headers)?;
    let digest = auth.session_digest(&headers);
    if let Some(expected) = expected {
        let digest = digest.ok_or_else(account_changed)?;
        let signed_out = sqlx::query(
            "DELETE FROM auth_sessions WHERE digest = $1 AND account_id = $2 AND expires_at > now()",
        ).bind(digest).bind(expected).execute(&auth.pool).await.map_err(|_| unavailable())?;
        if signed_out.rows_affected() == 0 {
            return Err(account_changed());
        }
    } else if let Some(digest) = digest {
        sqlx::query("DELETE FROM auth_sessions WHERE digest = $1")
            .bind(digest)
            .execute(&auth.pool)
            .await
            .map_err(|_| unavailable())?;
    }
    Ok(user_response(
        StatusCode::OK,
        None,
        Some(auth.cookie("", 0)?),
    ))
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::Request,
        middleware,
    };
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    async fn send(
        app: &Router,
        route: &str,
        body: Option<Value>,
        cookie: Option<&str>,
        origin: Option<&str>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut request = Request::builder().uri(route);
        let payload = if let Some(body) = body {
            request = request
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .header("x-switchyard-request", "1");
            Body::from(body.to_string())
        } else {
            Body::empty()
        };
        if let Some(cookie) = cookie {
            request = request.header(header::COOKIE, cookie);
        }
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        let response = app
            .clone()
            .oneshot(request.body(payload).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        let body = serde_json::from_slice(&to_bytes(body, 1024).await.unwrap()).unwrap();
        (parts.status, parts.headers, body)
    }

    fn set_cookie(headers: &HeaderMap) -> &str {
        let value = headers[header::SET_COOKIE].to_str().unwrap();
        assert!(value.contains("; Secure"));
        assert!(value.contains("; HttpOnly"));
        assert!(value.contains("; SameSite=Lax"));
        assert!(value.contains("; Path=/"));
        assert!(value.starts_with("__Host-switchyard_session="));
        value.split_once(';').unwrap().0
    }

    #[test]
    fn validates_email_and_salts_passwords() {
        assert_eq!(
            normalize_email(" L.K+test@EXAMPLE.com ").as_deref(),
            Some("l.k+test@example.com")
        );
        for invalid in [
            "x@y",
            "x..z@example.org",
            "x@-example.org",
            "x@sub..example.org",
            "x@@example.org",
        ] {
            assert!(normalize_email(invalid).is_none(), "{invalid}");
        }
        let first = hash_password(b"a test password").unwrap();
        let second = hash_password(b"a test password").unwrap();
        assert!(first.starts_with("$argon2id$v=19$"));
        assert_ne!(first, second);
    }

    #[tokio::test]
    async fn bounds_attempts_by_identity_and_overall() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://localhost/switchyard")
            .unwrap();
        assert!(Auth::new(pool.clone(), "http://switchyard.example".into()).is_err());
        let auth = Auth::new(pool, "http://127.0.0.1:8080".into()).unwrap();
        assert!(
            !auth
                .cookie("test-token", SESSION_SECONDS)
                .unwrap()
                .to_str()
                .unwrap()
                .contains("; Secure")
        );
        for _ in 0..MAX_ATTEMPTS {
            auth.charge_attempt("fixed@example.com").unwrap();
        }
        assert_eq!(
            auth.charge_attempt("fixed@example.com").unwrap_err().0,
            StatusCode::TOO_MANY_REQUESTS
        );
        for index in MAX_ATTEMPTS..MAX_TOTAL_ATTEMPTS {
            auth.charge_attempt(&format!("{index}@example.com"))
                .unwrap();
        }
        assert_eq!(
            auth.charge_attempt("other@example.com").unwrap_err().0,
            StatusCode::TOO_MANY_REQUESTS
        );
    }

    #[tokio::test]
    async fn account_session_is_opaque_rotated_expiring_and_revocable() {
        let Ok(database) = std::env::var("TEST_DATABASE_URL") else {
            eprintln!("TEST_DATABASE_URL is unset; skipping PostgreSQL authentication exercise");
            return;
        };
        let pool = PgPool::connect(&database).await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let origin = "https://switchyard.example";
        let auth = Auth::new(pool.clone(), origin.into()).unwrap();
        let app = router()
            .layer(middleware::from_fn_with_state(
                auth.clone(),
                require_browser_mutation,
            ))
            .with_state(auth);
        let email = format!("auth-{}@example.com", Uuid::new_v4());
        let password = "unique-long-password";
        let registration = json!({"name":"  Morgan Ellis  ","email":email.to_uppercase(),"password":password,"password_confirmation":password});

        let (status, _, _) = send(
            &app,
            "/register",
            Some(registration.clone()),
            None,
            Some("https://other.example"),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _, _) = send(&app, "/register", Some(registration.clone()), None, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let bad_request = Request::builder()
            .uri("/register")
            .method("POST")
            .header(header::ORIGIN, origin)
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(bad_request).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );

        let (status, headers, body) =
            send(&app, "/register", Some(registration), None, Some(origin)).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(body["user"]["name"], "Morgan Ellis");
        assert_eq!(body["user"]["email"], email);
        let id = Uuid::parse_str(body["user"]["id"].as_str().unwrap()).unwrap();
        let first = set_cookie(&headers);
        let token = first.split_once('=').unwrap().1;
        assert_eq!(token.len(), 64);
        let digest: Vec<u8> =
            sqlx::query_scalar("SELECT digest FROM auth_sessions WHERE account_id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(digest, Sha256::digest(token.as_bytes()).to_vec());
        let hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert_eq!(send(&app, "/me", None, Some(first), None).await.2, body);

        let wrong = json!({"email":email,"password":"wrong-password"});
        let unknown = json!({"email":format!("other-{email}"),"password":"wrong-password"});
        let (status, _, error) = send(&app, "/login", Some(wrong), None, Some(origin)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _, unknown_error) =
            send(&app, "/login", Some(unknown), None, Some(origin)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(error, unknown_error);

        let credentials = json!({"email":email,"password":password});
        let (status, headers, _) = send(
            &app,
            "/login",
            Some(credentials.clone()),
            Some(first),
            Some(origin),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let second = set_cookie(&headers);
        assert_ne!(first, second);
        assert_eq!(
            send(&app, "/me", None, Some(first), None).await.2,
            json!({"user":null})
        );
        assert_eq!(send(&app, "/me", None, Some(second), None).await.2, body);

        // Existing accounts keep the PHC string written by argon2 0.5.3.
        let legacy_hash = "$argon2id$v=19$m=19456,t=2,p=1$cHVibGljLXRlc3Qtc2FsdA$tB9EnpfvJ+mnEfTo1aqi7886tRIxTddXJPS8WQuoQqA";
        sqlx::query("UPDATE accounts SET password_hash = $1 WHERE id = $2")
            .bind(legacy_hash)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        let (status, headers, _) =
            send(&app, "/login", Some(credentials), None, Some(origin)).await;
        assert_eq!(status, StatusCode::OK);
        let third = set_cookie(&headers);
        sqlx::query("UPDATE auth_sessions SET expires_at = now() WHERE digest = $1")
            .bind(Sha256::digest(second.split_once('=').unwrap().1.as_bytes()).to_vec())
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            send(&app, "/me", None, Some(second), None).await.2,
            json!({"user":null})
        );
        assert_eq!(send(&app, "/me", None, Some(third), None).await.2, body);
        let (status, headers, logged_out) =
            send(&app, "/logout", Some(json!({})), Some(third), Some(origin)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(logged_out, json!({"user":null}));
        assert!(
            headers[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .contains("; Max-Age=0;")
        );
        assert_eq!(
            send(&app, "/me", None, Some(third), None).await.2,
            logged_out
        );
        sqlx::query("DELETE FROM accounts WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn forms_report_all_invalid_fields_without_authenticating() {
        let pool = PgPool::connect_lazy("postgres://localhost/switchyard").unwrap();
        let origin = "https://switchyard.example";
        let (mail, _) = tokio::sync::mpsc::unbounded_channel();
        let auth = Auth::with_mailer(pool, origin.into(), ResetMailer::test_sink(mail)).unwrap();
        let app = router().with_state(auth);
        for (route, data, fields) in [
            (
                "/register",
                json!({"name":" ", "email":"a@b", "password":"short"}),
                ["email", "name", "password", "password_confirmation"].as_slice(),
            ),
            (
                "/login",
                json!({"email":9}),
                ["email", "password"].as_slice(),
            ),
            ("/forgot-password", json!({}), ["email"].as_slice()),
            (
                "/reset-password",
                json!({"token":"bad", "password":"short", "password_confirmation":"different"}),
                ["password", "password_confirmation", "token"].as_slice(),
            ),
        ] {
            let (status, headers, body) = send(&app, route, Some(data), None, Some(origin)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(!headers.contains_key(header::SET_COOKIE));
            let errors = body["errors"].as_object().unwrap();
            assert_eq!(
                errors.keys().map(String::as_str).collect::<Vec<_>>(),
                fields
            );
            assert!(errors.values().all(|messages| messages[0].is_string()));
        }
    }

    #[tokio::test]
    async fn recovery_replaces_expires_and_consumes_tokens_and_revokes_sessions() {
        let Ok(database) = std::env::var("TEST_DATABASE_URL") else {
            eprintln!("TEST_DATABASE_URL is unset; skipping PostgreSQL recovery exercise");
            return;
        };
        let pool = PgPool::connect(&database).await.unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let origin = "https://switchyard.example";
        let (mail, mut inbox) = tokio::sync::mpsc::unbounded_channel();
        let auth =
            Auth::with_mailer(pool.clone(), origin.into(), ResetMailer::test_sink(mail)).unwrap();
        let app = router()
            .route(
                "/protected",
                get(|_: User| async { Json(json!({"authorized":true})) }),
            )
            .layer(middleware::from_fn_with_state(
                auth.clone(),
                require_browser_mutation,
            ))
            .with_state(auth.clone());
        let email = format!("recovery-{}@example.invalid", Uuid::new_v4());
        let old_password = "🧪".repeat(8);
        let registration = json!({"name":"Recovery test", "email":email, "password":old_password, "password_confirmation":old_password});
        let (status, first, registered) = send(
            &app,
            "/register",
            Some(registration.clone()),
            None,
            Some(origin),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let first = set_cookie(&first);
        let owner_id = Uuid::parse_str(registered["user"]["id"].as_str().unwrap()).unwrap();
        let other_email = format!("unaffected-{email}");
        let (status, other, _) = send(
            &app,
            "/register",
            Some(json!({
                "name":"Other developer", "email":other_email, "password":old_password,
                "password_confirmation":old_password
            })),
            None,
            Some(origin),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let other = set_cookie(&other);
        let (status, headers, conflict) =
            send(&app, "/register", Some(registration), None, Some(origin)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(conflict["errors"]["email"][0].is_string());
        assert!(!headers.contains_key(header::SET_COOKIE));
        let old_credentials = json!({"email":email, "password":old_password});
        let (status, second, _) = send(
            &app,
            "/login",
            Some(old_credentials.clone()),
            None,
            Some(origin),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let second = set_cookie(&second);
        let stale_hash: String =
            sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
                .bind(owner_id)
                .fetch_one(&pool)
                .await
                .unwrap();

        let (status, _, unknown) = send(
            &app,
            "/forgot-password",
            Some(json!({"email":format!("other-{email}")})),
            None,
            Some(origin),
        )
        .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        assert!(inbox.try_recv().is_err());
        let mut tokens = Vec::new();
        for _ in 0..3 {
            let (status, headers, message) = send(
                &app,
                "/forgot-password",
                Some(json!({"email":email})),
                None,
                Some(origin),
            )
            .await;
            assert_eq!(status, StatusCode::ACCEPTED);
            assert_eq!(message, unknown);
            assert!(!headers.contains_key(header::SET_COOKIE));
            let (recipient, link) = tokio::time::timeout(Duration::from_secs(2), inbox.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(recipient, email);
            let prefix = format!("{origin}/#reset-password=");
            let token = link.strip_prefix(&prefix).unwrap();
            let (digest, valid_for_hour): (Vec<u8>, bool) = sqlx::query_as(
                "SELECT digest, expires_at BETWEEN now() + interval '59 minutes' AND now() + interval '1 hour' FROM auth_password_resets WHERE account_id = $1",
            ).bind(owner_id).fetch_one(&pool).await.unwrap();
            assert!(digest == Sha256::digest(token.as_bytes()).to_vec());
            assert!(valid_for_hour);
            tokens.push(token.to_owned());
        }
        assert_eq!(
            send(
                &app,
                "/forgot-password",
                Some(json!({"email":email})),
                None,
                Some(origin)
            )
            .await
            .0,
            StatusCode::TOO_MANY_REQUESTS
        );

        let new_password = "changed test passphrase";
        let reset_form = |token: &str| json!({"token":token, "password":new_password, "password_confirmation":new_password});
        let (status, _, replaced) = send(
            &app,
            "/reset-password",
            Some(reset_form(&tokens[0])),
            None,
            Some(origin),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(replaced["errors"]["token"][0].is_string());
        sqlx::query(
            "UPDATE auth_password_resets SET expires_at = clock_timestamp() WHERE account_id = $1",
        )
        .bind(owner_id)
        .execute(&pool)
        .await
        .unwrap();
        let (status, _, expired) = send(
            &app,
            "/reset-password",
            Some(reset_form(&tokens[2])),
            None,
            Some(origin),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(expired, replaced);
        for session in [first, second] {
            assert_eq!(
                send(&app, "/protected", None, Some(session), None).await.0,
                StatusCode::OK
            );
        }

        sqlx::query("UPDATE auth_password_resets SET expires_at = clock_timestamp() + interval '1 hour' WHERE account_id = $1").bind(owner_id).execute(&pool).await.unwrap();
        let form = reset_form(&tokens[2]);
        let (left, right) = tokio::join!(
            send(
                &app,
                "/reset-password",
                Some(form.clone()),
                Some(first),
                Some(origin)
            ),
            send(
                &app,
                "/reset-password",
                Some(form.clone()),
                Some(second),
                Some(origin)
            )
        );
        let (success, loser) = if left.0 == StatusCode::OK {
            (left, right)
        } else {
            (right, left)
        };
        assert_eq!(success.0, StatusCode::OK);
        assert!(
            success.1[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .contains("; Max-Age=0;")
        );
        assert_eq!(
            (loser.0, loser.2),
            (StatusCode::UNPROCESSABLE_ENTITY, replaced.clone())
        );
        let (status, _, reused) =
            send(&app, "/reset-password", Some(form), None, Some(origin)).await;
        assert_eq!(
            (status, reused),
            (StatusCode::UNPROCESSABLE_ENTITY, replaced)
        );
        for session in [first, second] {
            assert_eq!(
                send(&app, "/protected", None, Some(session), None).await.0,
                StatusCode::UNAUTHORIZED
            );
        }
        assert_eq!(
            send(&app, "/protected", None, Some(other), None).await.0,
            StatusCode::OK
        );
        assert_eq!(
            auth.start_verified_session(&HeaderMap::new(), owner_id, &email, &stale_hash)
                .await
                .unwrap_err()
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(&app, "/login", Some(old_credentials), None, Some(origin))
                .await
                .0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            send(
                &app,
                "/login",
                Some(json!({"email":email,"password":new_password})),
                None,
                Some(origin)
            )
            .await
            .0,
            StatusCode::OK
        );
        let (failed_sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        drop(receiver);
        for mailer in [ResetMailer::Disabled, ResetMailer::test_sink(failed_sender)] {
            let expected_status = if mailer.configured() {
                StatusCode::ACCEPTED
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            };
            let other_auth = Auth::with_mailer(pool.clone(), origin.into(), mailer).unwrap();
            let recovery_app = router().with_state(other_auth);
            let (known_status, _, known_answer) = send(
                &recovery_app,
                "/forgot-password",
                Some(json!({"email":email})),
                None,
                Some(origin),
            )
            .await;
            let (unknown_status, _, unknown_answer) = send(
                &recovery_app,
                "/forgot-password",
                Some(json!({"email":format!("unknown-{email}")})),
                None,
                Some(origin),
            )
            .await;
            assert_eq!(
                (known_status, unknown_status),
                (expected_status, expected_status)
            );
            assert_eq!(known_answer, unknown_answer);
        }
        sqlx::query("DELETE FROM accounts WHERE id = $1 OR email = $2")
            .bind(owner_id)
            .bind(other_email)
            .execute(&pool)
            .await
            .unwrap();
    }
}
mod recovery;
mod settings;
mod validation;
