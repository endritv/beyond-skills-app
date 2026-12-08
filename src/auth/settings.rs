use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use uuid::Uuid;

use super::{
    Auth, AuthError, MAX_PASSWORD_BYTES, User, unavailable, user_response,
    validation::{self, Body, Errors, Failure, field_error},
};

fn inactive_session() -> AuthError {
    AuthError(StatusCode::UNAUTHORIZED, "Sign in to continue.")
}

fn incorrect_password() -> Failure {
    field_error("current_password", "Current password is incorrect.")
}

pub(super) async fn update(
    State(auth): State<Auth>,
    user: User,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, Failure> {
    let fields = validation::read(body)?;
    let mut errors = Errors::default();
    let name = errors.name(&fields).to_owned();
    let email = errors.email(&fields);
    let current_password = validation::text(&fields, "current_password");
    if !email.is_empty() && email != user.email {
        if current_password.is_empty() {
            errors.add(
                "current_password",
                "Enter your current password to change email.",
            );
        } else if current_password.len() > MAX_PASSWORD_BYTES {
            errors.add("current_password", "Your password is too long.");
        }
    }
    errors.finish()?;

    let verified_hash = if email != user.email {
        auth.charge_attempt(&format!("account-email:{}", user.id))?;
        let hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
            .bind(user.id)
            .fetch_optional(&auth.pool)
            .await
            .map_err(|_| unavailable())?
            .ok_or_else(inactive_session)?;
        let password = current_password.to_owned();
        Some(
            auth.password_work(move || {
                let parsed = PasswordHash::new(&hash).map_err(|_| unavailable())?;
                let valid = Argon2::default()
                    .verify_password(password.as_bytes(), &parsed)
                    .is_ok();
                Ok(valid.then_some(hash))
            })
            .await?
            .ok_or_else(incorrect_password)?,
        )
    } else {
        None
    };

    let digest = auth.session_digest(&headers).ok_or_else(inactive_session)?;
    let mut transaction = auth.pool.begin().await.map_err(|_| unavailable())?;
    // Use the same account-first locking order as password recovery.
    let (stored_email, stored_hash): (String, String) =
        sqlx::query_as("SELECT email, password_hash FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
            .bind(user.id)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|_| unavailable())?
            .ok_or_else(inactive_session)?;
    sqlx::query_scalar::<_, Uuid>(
        "SELECT account_id FROM auth_sessions
         WHERE digest = $1 AND account_id = $2 AND expires_at > clock_timestamp() FOR UPDATE",
    )
    .bind(digest)
    .bind(user.id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| unavailable())?
    .ok_or_else(inactive_session)?;
    let changing_email = email != stored_email;
    if changing_email && verified_hash.as_ref() != Some(&stored_hash) {
        return Err(incorrect_password());
    }
    sqlx::query("UPDATE accounts SET name = $2, email = $3 WHERE id = $1")
        .bind(user.id)
        .bind(&name)
        .bind(&email)
        .execute(&mut *transaction)
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .is_some_and(|error| error.is_unique_violation())
            {
                field_error("email", "An account already uses this email address.")
            } else {
                unavailable().into()
            }
        })?;
    if changing_email {
        sqlx::query("DELETE FROM auth_password_resets WHERE account_id = $1")
            .bind(user.id)
            .execute(&mut *transaction)
            .await
            .map_err(|_| unavailable())?;
    }
    transaction.commit().await.map_err(|_| unavailable())?;
    Ok(user_response(
        StatusCode::OK,
        Some(User {
            id: user.id,
            name,
            email,
        }),
        None,
    ))
}
