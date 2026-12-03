use std::sync::{Arc, Mutex, PoisonError};

use anyhow::Context;
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::Mailbox,
    transport::smtp::authentication::Credentials,
};
use secrecy::ExposeSecret;

use crate::config::MailConfig;

type Transport = AsyncSmtpTransport<Tokio1Executor>;

#[derive(Clone)]
pub struct Mailer {
    brand: Arc<str>,
    public_origin: Arc<str>,
    delivery: Delivery,
}

#[derive(Clone)]
enum Delivery {
    Smtp {
        transport: Transport,
        from: Mailbox,
    },
    /// Keeps messages so tests can read them.
    Memory(Arc<Mutex<Vec<SentMail>>>),
}

#[derive(Clone, Debug)]
pub struct SentMail {
    pub to: String,
    pub body: String,
}

impl Mailer {
    pub fn new(config: &MailConfig, brand: &str, public_origin: &str) -> anyhow::Result<Self> {
        let (builder, from) = match config {
            MailConfig::Gmail {
                address,
                app_password,
            } => {
                let login =
                    Credentials::new(address.clone(), app_password.expose_secret().to_owned());
                let address = address
                    .parse()
                    .context("MAIL_NAME is not an email address")?;
                (
                    Transport::relay("smtp.gmail.com")?.credentials(login),
                    Mailbox::new(Some(brand.to_owned()), address),
                )
            }
            MailConfig::Smtp { url, from } => (
                Transport::from_url(url.expose_secret())
                    // The original error could repeat the password.
                    .map_err(|_| anyhow::anyhow!("SMTP_URL is not valid"))?,
                from.parse().context("MAIL_FROM is not valid")?,
            ),
        };
        let transport = builder.build();
        Ok(Self::with(
            Delivery::Smtp { transport, from },
            brand,
            public_origin,
        ))
    }

    /// Logs whether the mail server accepts us. Sends nothing.
    pub fn check_in_background(&self) {
        if let Delivery::Smtp { transport, .. } = &self.delivery {
            let transport = transport.clone();
            tokio::spawn(async move {
                match transport.test_connection().await {
                    Ok(true) => tracing::info!("mail server is ready"),
                    Ok(false) => tracing::error!("mail server did not answer correctly"),
                    Err(error) => tracing::error!(%error, "mail server refused us"),
                }
            });
        }
    }

    #[must_use]
    pub fn memory(brand: &str, public_origin: &str) -> Self {
        Self::with(Delivery::Memory(Arc::default()), brand, public_origin)
    }

    fn with(delivery: Delivery, brand: &str, public_origin: &str) -> Self {
        Self {
            brand: brand.into(),
            public_origin: public_origin.into(),
            delivery,
        }
    }

    #[must_use]
    pub fn sent(&self) -> Vec<SentMail> {
        match &self.delivery {
            Delivery::Memory(sent) => sent.lock().unwrap_or_else(PoisonError::into_inner).clone(),
            Delivery::Smtp { .. } => Vec::new(),
        }
    }

    // The token follows '#', so it never reaches server logs.
    pub fn verify_email(&self, to: &str, token: &str) {
        self.send(
            to,
            "Confirm your email",
            format!(
                "Open this link to confirm your email. It works for 24 hours.\n\n{}/verify-email#{token}\n",
                self.public_origin
            ),
        );
    }

    pub fn reset_password(&self, to: &str, token: &str) {
        self.send(
            to,
            "Reset your password",
            format!(
                "Open this link to choose a new password. It works for 30 minutes.\n\n{}/reset-password#{token}\n\nIf you did not ask for this, ignore this email.\n",
                self.public_origin
            ),
        );
    }

    pub fn already_registered(&self, to: &str) {
        self.send(
            to,
            "You already have an account",
            format!(
                "Someone tried to sign up with this email. You already have an account.\n\nLog in: {0}/login\nForgot your password: {0}/forgot-password\n",
                self.public_origin
            ),
        );
    }

    /// Sends in the background, so a slow mail server never delays a reply.
    fn send(&self, to: &str, subject: &str, body: String) {
        let (transport, from) = match &self.delivery {
            Delivery::Memory(sent) => {
                let mail = SentMail {
                    to: to.to_owned(),
                    body,
                };
                sent.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(mail);
                return;
            }
            Delivery::Smtp { transport, from } => (transport.clone(), from.clone()),
        };
        let Ok(to) = to.parse::<Mailbox>() else {
            tracing::error!("stored email address is not valid");
            return;
        };
        let message = Message::builder()
            .from(from)
            .to(to)
            .subject(format!("{}: {subject}", self.brand))
            .body(body);
        tokio::spawn(async move {
            match message {
                Ok(message) => {
                    if let Err(error) = transport.send(message).await {
                        tracing::error!(%error, "email could not be sent");
                    }
                }
                Err(error) => tracing::error!(%error, "email could not be built"),
            }
        });
    }
}
