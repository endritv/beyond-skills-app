use std::time::Duration;

use axum::{
    Json,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use super::{
    Auth, AuthError, MAX_ATTEMPTS, charge, hash_password, random_token, unavailable,
    validation::{self, Body, Errors, Failure, field_error},
};

const FORGOT_LIMIT: u16 = 3;
const REQUEST_FLOOR: Duration = Duration::from_millis(120);
const ACCEPTED: &str = "If an account exists for that email, a password reset link is on its way.";
const INVALID_LINK: &str = "This password reset link is invalid or expired. Request a new link.";

pub(super) async fn forgot(State(auth): State<Auth>, body: Body) -> Result<Response, Failure> {
    let fields = validation::read(body)?;
    let mut errors = Errors::default();
    let email = errors.email(&fields);
    errors.finish()?;
    if !auth.mailer.configured() {
        return Err(AuthError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Password recovery is unavailable.",
        )
        .into());
    }
    charge(&auth.recovery_requests, &email, FORGOT_LIMIT)?;

    let ready = Instant::now() + REQUEST_FLOOR;
    let token = random_token()?;
    let saved = sqlx::query(
        "WITH owner AS (SELECT id FROM accounts WHERE email = $1 FOR NO KEY UPDATE)
         INSERT INTO auth_password_resets (account_id, digest, expires_at)
         SELECT id, $2, clock_timestamp() + interval '1 hour' FROM owner
         ON CONFLICT (account_id) DO UPDATE
         SET digest = EXCLUDED.digest, expires_at = EXCLUDED.expires_at",
    )
    .bind(&email)
    .bind(Sha256::digest(token.as_bytes()).to_vec())
    .execute(&auth.pool)
    .await
    .map(|result| result.rows_affected() != 0)
    .map_err(|_| unavailable());
    if matches!(&saved, Ok(true)) {
        let link = format!("{}/#reset-password={token}", auth.origin);
        tokio::spawn(async move {
            if auth.mailer.send(&email, &link).await.is_err() {
                eprintln!("Password recovery email delivery failed.");
            }
        });
    }
    sleep_until(ready).await;
    saved?;
    Ok((
        StatusCode::ACCEPTED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"message": ACCEPTED})),
    )
        .into_response())
}

pub(super) async fn reset(State(auth): State<Auth>, body: Body) -> Result<Response, Failure> {
    let fields = validation::read(body)?;
    let mut errors = Errors::default();
    let token = validation::text(&fields, "token");
    if token.len() != 64
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        errors.add("token", INVALID_LINK);
    }
    let password = errors.password(&fields, true).to_owned();
    errors.finish()?;

    let digest = Sha256::digest(token.as_bytes());
    charge(
        &auth.recovery_attempts,
        &super::hex_string(&digest),
        MAX_ATTEMPTS,
    )?;
    let invalid_link = || field_error("token", INVALID_LINK);
    let owner_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT account_id FROM auth_password_resets WHERE digest = $1 AND expires_at > clock_timestamp()",
    )
    .bind(&digest[..])
    .fetch_optional(&auth.pool)
    .await
    .map_err(|_| unavailable())?
    .ok_or_else(invalid_link)?;
    let password_hash = auth
        .password_work(move || hash_password(password.as_bytes()))
        .await?;

    let mut transaction = auth.pool.begin().await.map_err(|_| unavailable())?;
    sqlx::query_scalar::<_, Uuid>("SELECT id FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(owner_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|_| unavailable())?
        .ok_or_else(invalid_link)?;
    sqlx::query_scalar::<_, Uuid>(
        "DELETE FROM auth_password_resets WHERE account_id = $1 AND digest = $2
         AND expires_at > clock_timestamp() RETURNING account_id",
    )
    .bind(owner_id)
    .bind(&digest[..])
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| unavailable())?
    .ok_or_else(invalid_link)?;
    sqlx::query("UPDATE accounts SET password_hash = $2 WHERE id = $1")
        .bind(owner_id)
        .bind(password_hash)
        .execute(&mut *transaction)
        .await
        .map_err(|_| unavailable())?;
    sqlx::query("DELETE FROM auth_sessions WHERE account_id = $1")
        .bind(owner_id)
        .execute(&mut *transaction)
        .await
        .map_err(|_| unavailable())?;
    let cookie = auth.cookie("", 0)?;
    transaction.commit().await.map_err(|_| unavailable())?;
    Ok((
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        [(header::SET_COOKIE, cookie)],
        Json(json!({"message": "Password updated. Sign in with your new password."})),
    )
        .into_response())
}
