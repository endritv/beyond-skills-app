use std::collections::BTreeMap;

use axum::{
    Json,
    extract::rejection::JsonRejection,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Map, Value, json};

use super::{AuthError, MAX_PASSWORD_BYTES, normalize_email};

pub(super) type Body = Result<Json<Value>, JsonRejection>;
pub(super) type Fields = Map<String, Value>;

#[derive(Default)]
pub(super) struct Errors(BTreeMap<&'static str, [&'static str; 1]>);

pub(super) enum Failure {
    Auth(AuthError),
    Invalid(Errors),
}

impl From<AuthError> for Failure {
    fn from(error: AuthError) -> Self {
        Self::Auth(error)
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        match self {
            Self::Auth(error) => error.into_response(),
            Self::Invalid(errors) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                [(header::CACHE_CONTROL, "no-store")],
                Json(json!({"error": "Check the highlighted fields.", "errors": errors.0})),
            )
                .into_response(),
        }
    }
}

pub(super) fn field_error(field: &'static str, message: &'static str) -> Failure {
    Failure::Invalid(Errors(BTreeMap::from([(field, [message])])))
}

pub(super) fn read(body: Body) -> Result<Fields, Failure> {
    match body {
        Ok(Json(Value::Object(fields))) => Ok(fields),
        Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            Err(AuthError(StatusCode::PAYLOAD_TOO_LARGE, "Request is too large.").into())
        }
        _ => Err(field_error("form", "Send an account form as JSON.")),
    }
}

pub(super) fn text<'a>(fields: &'a Fields, name: &str) -> &'a str {
    fields.get(name).and_then(Value::as_str).unwrap_or_default()
}

impl Errors {
    pub fn add(&mut self, field: &'static str, message: &'static str) {
        self.0.insert(field, [message]);
    }

    pub fn name<'a>(&mut self, fields: &'a Fields) -> &'a str {
        let name = text(fields, "name").trim();
        if name.is_empty() {
            self.add("name", "Enter your display name.");
        } else if name.chars().count() > 60 || name.chars().any(char::is_control) {
            self.add(
                "name",
                "Use up to 60 characters without control characters.",
            );
        }
        name
    }

    pub fn email(&mut self, fields: &Fields) -> String {
        let email = text(fields, "email");
        if let Some(email) = normalize_email(email) {
            email
        } else {
            self.add(
                "email",
                if email.trim().is_empty() {
                    "Enter your email address."
                } else {
                    "Enter a valid email address."
                },
            );
            String::new()
        }
    }

    pub fn password<'a>(&mut self, fields: &'a Fields, creating: bool) -> &'a str {
        let password = text(fields, "password");
        if password.is_empty() {
            self.add("password", "Enter your password.");
        } else if creating
            && (password.len() > MAX_PASSWORD_BYTES
                || !(8..=128).contains(&password.chars().count()))
        {
            self.add("password", "Use a password of 8 to 128 characters.");
        } else if password.len() > MAX_PASSWORD_BYTES {
            self.add("password", "Your password is too long.");
        }
        if creating {
            let confirmation = text(fields, "password_confirmation");
            if confirmation.is_empty() {
                self.add("password_confirmation", "Confirm your password.");
            } else if confirmation != password {
                self.add("password_confirmation", "Passwords do not match.");
            }
        }
        password
    }

    pub fn finish(self) -> Result<(), Failure> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Failure::Invalid(self))
        }
    }
}
