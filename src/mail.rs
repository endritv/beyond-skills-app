use std::{env, fs, sync::Arc, time::Duration};

use lettre::message::Mailbox;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use reqwest::Url;

#[derive(Clone)]
pub(crate) enum ResetMailer {
    Disabled,
    Smtp {
        transport: Arc<AsyncSmtpTransport<Tokio1Executor>>,
        from: Mailbox,
    },
    #[cfg(test)]
    Test(tokio::sync::mpsc::UnboundedSender<(String, String)>),
}

impl ResetMailer {
    pub(crate) fn from_env() -> Result<Self, String> {
        let address = if let Some(path) = env::var_os("SWITCHYARD_SMTP_URL_FILE") {
            fs::read_to_string(path).map_err(|_| "Could not read the SMTP configuration.")?
        } else {
            env::var("SWITCHYARD_SMTP_URL").unwrap_or_default()
        };
        if address.trim().is_empty() {
            return Ok(Self::Disabled);
        }
        let address = address.trim();
        let origin = env::var("SWITCHYARD_ORIGIN").unwrap_or_default();
        validate_transport(address, &origin)?;
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(address)
            .map_err(|_| "Invalid SMTP configuration.")?
            .timeout(Some(Duration::from_secs(10)))
            .build();
        let from = env::var("SWITCHYARD_MAIL_FROM")
            .map_err(|_| "Configure the sender address in SWITCHYARD_MAIL_FROM.")?
            .parse()
            .map_err(|_| "Invalid sender address in SWITCHYARD_MAIL_FROM.")?;
        Ok(Self::Smtp {
            transport: Arc::new(transport),
            from,
        })
    }

    pub(crate) fn configured(&self) -> bool {
        !matches!(self, Self::Disabled)
    }

    #[cfg(test)]
    pub(crate) fn test_sink(sender: tokio::sync::mpsc::UnboundedSender<(String, String)>) -> Self {
        Self::Test(sender)
    }

    pub(crate) async fn send(&self, email: &str, link: &str) -> Result<(), String> {
        match self {
            Self::Disabled => Err("Email delivery is disabled.".into()),
            #[cfg(test)]
            Self::Test(tx) => tx
                .send((email.to_owned(), link.to_owned()))
                .map_err(|_| "Test inbox is closed.".into()),
            Self::Smtp { transport, from } => {
                let message = Message::builder()
                    .from(from.clone())
                    .to(email.parse().map_err(|_| "Invalid recipient address.")?)
                    .subject("Reset your Switchyard password")
                    .body(format!("Someone requested a new password for your Switchyard account.\n\nOpen this link within one hour to choose a new password:\n\n{link}\n\nIf you didn't request this, you can ignore this email."))
                    .map_err(|_| "Could not create the password reset email.")?;
                transport
                    .send(message)
                    .await
                    .map(|_| ())
                    .map_err(|_| "SMTP delivery failed.".into())
            }
        }
    }
}

fn validate_transport(address: &str, origin: &str) -> Result<(), String> {
    let url = Url::parse(address).map_err(|_| "Invalid SMTP URL.")?;
    let encrypted = match url.scheme() {
        "smtps" => url.query().is_none(),
        "smtp" => url.query() == Some("tls=required"),
        _ => false,
    };
    let local_origin = matches!(
        Url::parse(origin).ok().as_ref().and_then(Url::host_str),
        Some("localhost" | "127.0.0.1" | "[::1]")
    );
    let local_inbox = local_origin
        && url.scheme() == "smtp"
        && url.query().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some("mailpit" | "localhost" | "127.0.0.1" | "[::1]")
        );
    if url.host().is_none() || url.fragment().is_some() || !(encrypted || local_inbox) {
        return Err(
            "Use SMTPS or require STARTTLS. Plain SMTP is available for a local development inbox."
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_transport;

    #[test]
    fn shared_deployments_require_encryption_even_with_the_compose_inbox() {
        let public = "https://switchyard.example";
        assert!(validate_transport("smtp://mailpit:1025", "http://127.0.0.1:3108").is_ok());
        assert!(validate_transport("smtp://mailpit:1025", public).is_err());
        assert!(validate_transport("smtp://user:demo@localhost", "http://localhost").is_err());
        assert!(validate_transport("smtp://relay.example?tls=opportunistic", public).is_err());
        assert!(validate_transport("smtp://relay.example?tls=required", public).is_ok());
        assert!(validate_transport("smtps://relay.example", public).is_ok());
    }
}
