//! Settings from environment variables. Nothing else reads the environment.

use std::{collections::BTreeSet, net::SocketAddr, str::FromStr, time::Duration};

use secrecy::SecretString;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{0} is required")]
    Missing(&'static str),
    // The value is left out on purpose: it could be a secret.
    #[error("{0} has an invalid value")]
    Invalid(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    Json,
    Pretty,
}

impl FromStr for LogFormat {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "json" => Ok(Self::Json),
            "pretty" => Ok(Self::Pretty),
            _ => Err(()),
        }
    }
}

/// What request handlers need to know.
#[derive(Debug, Clone)]
pub struct WebSettings {
    /// Such as https://example.com, with no slash at the end.
    pub public_origin: String,
    pub allowed_countries: BTreeSet<String>,
    /// The only person who can use the admin pages, once their email is confirmed.
    pub admin_email: String,
}

const DEFAULT_ADMIN: &str = "zubaerislam703@gmail.com";

const SESSION_SECONDS: u32 = 60 * 24 * 60 * 60;
const GUEST_COOKIE_SECONDS: u32 = 30 * 24 * 60 * 60;

impl WebSettings {
    #[must_use]
    pub fn is_admin(&self, email: &str, verified: bool) -> bool {
        verified && email.eq_ignore_ascii_case(&self.admin_email)
    }

    fn is_https(&self) -> bool {
        self.public_origin.starts_with("https://")
    }

    /// Browsers accept the `__Host-` prefix only over HTTPS.
    #[must_use]
    pub fn cookie_name(&self) -> &'static str {
        if self.is_https() {
            "__Host-session"
        } else {
            "session"
        }
    }

    #[must_use]
    pub fn guest_cookie_name(&self) -> &'static str {
        if self.is_https() {
            "__Host-guest"
        } else {
            "guest"
        }
    }

    #[must_use]
    pub fn session_cookie(&self, token: &str) -> String {
        self.named_cookie(self.cookie_name(), token, SESSION_SECONDS)
    }

    #[must_use]
    pub fn guest_cookie(&self, token: &str) -> String {
        self.named_cookie(self.guest_cookie_name(), token, GUEST_COOKIE_SECONDS)
    }

    #[must_use]
    pub fn clear_cookie(&self) -> String {
        self.named_cookie(self.cookie_name(), "", 0)
    }

    fn named_cookie(&self, name: &str, value: &str, max_age: u32) -> String {
        let secure = if self.is_https() { "; Secure" } else { "" };
        format!("{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}")
    }
}

#[derive(Debug, Default)]
pub struct AiConfig {
    pub gemini_key: Option<SecretString>,
    /// On the free tier Google may read prompts, so people are warned.
    pub gemini_paid: bool,
    /// Azure AI Speech: a natural Bangla voice. Both are needed.
    pub azure_speech: Option<(SecretString, String)>,
    pub local: LocalAi,
    /// A pretend AI for local work.
    pub fake: bool,
    pub budget: Budget,
    /// Who made the assistant, for "who are you?". Empty: not said.
    pub maker: Option<String>,
}

/// Addresses of AI on our own machine. Empty ones are off.
#[derive(Debug, Default)]
pub struct LocalAi {
    /// Ollama's address, and the name of its model.
    pub chat: Option<(String, String)>,
    /// Ollama's address, and the name of its embedding model.
    pub embed: Option<(String, String)>,
    /// `SearXNG`.
    pub search_url: Option<String>,
    /// Piper, which speaks.
    pub speech_url: Option<String>,
    /// whisper.cpp, which hears.
    pub hearing_url: Option<String>,
}

/// Whole-site limits. Zero means no paid calls.
#[derive(Debug, Clone, Copy, Default)]
pub struct Budget {
    pub daily_micros: i64,
    pub monthly_micros: i64,
}

#[derive(Debug)]
pub enum MailConfig {
    Gmail {
        address: String,
        app_password: SecretString,
    },
    Smtp {
        url: SecretString,
        from: String,
    },
}

#[derive(Debug)]
pub struct Config {
    pub web: WebSettings,
    pub app_name: String,
    pub mail: MailConfig,
    pub ai: AiConfig,
    pub bind_addr: SocketAddr,
    pub database_url: SecretString,
    pub database_max_connections: u32,
    pub log_format: LogFormat,
    pub request_timeout: Duration,
    pub shutdown_grace: Duration,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        // Compose passes unset variables as empty strings.
        let get = |name: &str| get(name).filter(|value| !value.is_empty());

        Ok(Self {
            web: WebSettings {
                public_origin: origin(get("PUBLIC_URL"))?,
                allowed_countries: countries(get("ALLOWED_COUNTRIES"))?,
                admin_email: get("ADMIN_EMAIL").map_or_else(
                    || DEFAULT_ADMIN.to_owned(),
                    |email| email.trim().to_lowercase(),
                ),
            },
            app_name: get("APP_NAME").unwrap_or_else(|| "Pocket".to_owned()),
            mail: mail(&get)?,
            ai: AiConfig {
                gemini_key: get("GEMINI_API_KEY").map(SecretString::from),
                gemini_paid: parse("GEMINI_PAID", get("GEMINI_PAID"), false)?,
                azure_speech: match (get("AZURE_SPEECH_KEY"), get("AZURE_SPEECH_REGION")) {
                    (Some(key), Some(region)) => Some((SecretString::from(key), region)),
                    (Some(_), None) => return Err(ConfigError::Missing("AZURE_SPEECH_REGION")),
                    (None, _) => None,
                },
                maker: get("APP_MAKER"),
                local: LocalAi {
                    chat: match (get("LOCAL_AI_MODEL"), address("LOCAL_AI_URL", &get)?) {
                        (Some(model), Some(url)) => Some((url, model)),
                        (Some(_), None) => return Err(ConfigError::Missing("LOCAL_AI_URL")),
                        (None, _) => None,
                    },
                    embed: match (get("LOCAL_EMBED_MODEL"), address("LOCAL_AI_URL", &get)?) {
                        (Some(model), Some(url)) => Some((url, model)),
                        (Some(_), None) => return Err(ConfigError::Missing("LOCAL_AI_URL")),
                        (None, _) => None,
                    },
                    search_url: address("SEARCH_URL", &get)?,
                    speech_url: address("SPEECH_URL", &get)?,
                    hearing_url: address("HEARING_URL", &get)?,
                },
                fake: parse("AI_FAKE", get("AI_FAKE"), false)?,
                budget: Budget {
                    daily_micros: dollars("AI_DAILY_BUDGET_USD", get("AI_DAILY_BUDGET_USD"))?,
                    monthly_micros: dollars("AI_MONTHLY_BUDGET_USD", get("AI_MONTHLY_BUDGET_USD"))?,
                },
            },
            bind_addr: parse(
                "BIND_ADDR",
                get("BIND_ADDR"),
                SocketAddr::from(([127, 0, 0, 1], 8000)),
            )?,
            database_url: get("DATABASE_URL")
                .map(SecretString::from)
                .ok_or(ConfigError::Missing("DATABASE_URL"))?,
            database_max_connections: positive(
                "DATABASE_MAX_CONNECTIONS",
                get("DATABASE_MAX_CONNECTIONS"),
                10,
            )?,
            log_format: parse("LOG_FORMAT", get("LOG_FORMAT"), LogFormat::Json)?,
            request_timeout: seconds(
                "REQUEST_TIMEOUT_SECONDS",
                get("REQUEST_TIMEOUT_SECONDS"),
                15,
            )?,
            shutdown_grace: seconds("SHUTDOWN_GRACE_SECONDS", get("SHUTDOWN_GRACE_SECONDS"), 30)?,
        })
    }
}

fn parse<T: FromStr>(
    name: &'static str,
    value: Option<String>,
    default: T,
) -> Result<T, ConfigError> {
    value.map_or(Ok(default), |value| {
        value.parse().map_err(|_| ConfigError::Invalid(name))
    })
}

/// Gmail is used when its two settings are present.
fn mail(get: &impl Fn(&str) -> Option<String>) -> Result<MailConfig, ConfigError> {
    match (get("MAIL_NAME"), get("APP_PASSWORD")) {
        (Some(address), Some(password)) => Ok(MailConfig::Gmail {
            address,
            // Google shows app passwords with spaces that are not part of them.
            app_password: password.split_whitespace().collect::<String>().into(),
        }),
        (Some(_), None) => Err(ConfigError::Missing("APP_PASSWORD")),
        (None, Some(_)) => Err(ConfigError::Missing("MAIL_NAME")),
        (None, None) => Ok(MailConfig::Smtp {
            url: get("SMTP_URL")
                .map(SecretString::from)
                .ok_or(ConfigError::Missing("SMTP_URL"))?,
            from: get("MAIL_FROM").ok_or(ConfigError::Missing("MAIL_FROM"))?,
        }),
    }
}

fn dollars(name: &'static str, value: Option<String>) -> Result<i64, ConfigError> {
    let amount = parse(name, value, 0.0_f64)?;
    if !(0.0..=1_000_000.0).contains(&amount) {
        return Err(ConfigError::Invalid(name));
    }
    // In range, so nothing is lost.
    #[allow(clippy::cast_possible_truncation)]
    Ok((amount * 1_000_000.0).round() as i64)
}

fn address(
    name: &'static str,
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Option<String>, ConfigError> {
    let Some(value) = get(name) else {
        return Ok(None);
    };
    match url::Url::parse(&value) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => Ok(Some(value)),
        _ => Err(ConfigError::Invalid(name)),
    }
}

fn origin(value: Option<String>) -> Result<String, ConfigError> {
    let value = value.ok_or(ConfigError::Missing("PUBLIC_URL"))?;
    let invalid = ConfigError::Invalid("PUBLIC_URL");
    match url::Url::parse(&value) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => {
            Ok(url.origin().ascii_serialization())
        }
        _ => Err(invalid),
    }
}

/// Closed by default: an empty list means nobody can sign up.
fn countries(value: Option<String>) -> Result<BTreeSet<String>, ConfigError> {
    let codes: BTreeSet<String> = value
        .unwrap_or_default()
        .split(',')
        .map(|code| code.trim().to_uppercase())
        .filter(|code| !code.is_empty())
        .collect();
    if codes
        .iter()
        .all(|code| code.len() == 2 && code.chars().all(|c| c.is_ascii_uppercase()))
    {
        Ok(codes)
    } else {
        Err(ConfigError::Invalid("ALLOWED_COUNTRIES"))
    }
}

fn positive(name: &'static str, value: Option<String>, default: u32) -> Result<u32, ConfigError> {
    match parse(name, value, default)? {
        0 => Err(ConfigError::Invalid(name)),
        number => Ok(number),
    }
}

fn seconds(
    name: &'static str,
    value: Option<String>,
    default: u32,
) -> Result<Duration, ConfigError> {
    positive(name, value, default).map(|number| Duration::from_secs(number.into()))
}

#[cfg(test)]
mod tests {
    use secrecy::ExposeSecret;

    use super::*;

    const REQUIRED: [(&str, &str); 3] = [
        ("PUBLIC_URL", "https://example.com/"),
        ("SMTP_URL", "smtp://mail"),
        ("MAIL_FROM", "a@example.com"),
    ];

    fn load(vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| {
            vars.iter()
                .chain(&REQUIRED)
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn uses_safe_defaults() {
        let config = load(&[("DATABASE_URL", "postgres://x")]).unwrap();
        assert!(config.bind_addr.ip().is_loopback());
        assert_eq!(config.log_format, LogFormat::Json);
        assert_eq!(config.request_timeout, Duration::from_secs(15));
    }

    #[test]
    fn https_cookies_are_locked_down_and_countries_start_closed() {
        let web = load(&[("DATABASE_URL", "postgres://x")]).unwrap().web;
        assert_eq!(web.public_origin, "https://example.com");
        assert!(web.allowed_countries.is_empty());
        let cookie = web.session_cookie("t");
        for part in [
            "__Host-session=t",
            "Secure",
            "HttpOnly",
            "SameSite=Lax",
            "Path=/",
        ] {
            assert!(cookie.contains(part), "{part}");
        }
    }

    #[test]
    fn gmail_needs_both_settings_and_stays_hidden() {
        let db = ("DATABASE_URL", "postgres://x");
        let name = ("MAIL_NAME", "a@gmail.com");
        let password = ("APP_PASSWORD", "aaaa bbbb cccc dddd");
        assert!(load(&[db, name]).is_err());
        assert!(load(&[db, password]).is_err());

        let config = load(&[db, name, password]).unwrap();
        assert!(!format!("{config:?}").contains("bbbb"));
        let MailConfig::Gmail { app_password, .. } = config.mail else {
            panic!("expected Gmail");
        };
        assert_eq!(app_password.expose_secret(), "aaaabbbbccccdddd");
    }

    #[test]
    fn ai_spending_is_off_until_a_budget_is_set() {
        let db = ("DATABASE_URL", "postgres://x");
        assert_eq!(load(&[db]).unwrap().ai.budget.daily_micros, 0);
        let set = load(&[db, ("AI_DAILY_BUDGET_USD", "1.5")]).unwrap();
        assert_eq!(set.ai.budget.daily_micros, 1_500_000);
    }

    #[test]
    fn only_the_admin_email_is_admin_once_confirmed() {
        let db = ("DATABASE_URL", "postgres://x");
        let web = load(&[db]).unwrap().web;
        assert!(web.is_admin("ZubaerIslam703@gmail.com", true));
        assert!(!web.is_admin("zubaerislam703@gmail.com", false));
        assert!(!web.is_admin("any@x.com", true));
        let web = load(&[db, ("ADMIN_EMAIL", " Me@x.com ")]).unwrap().web;
        assert!(web.is_admin("me@x.com", true));
    }

    #[test]
    fn local_ai_needs_both_settings() {
        let db = ("DATABASE_URL", "postgres://x");
        let model = ("LOCAL_AI_MODEL", "m");
        assert!(load(&[db]).unwrap().ai.local.chat.is_none());
        assert!(load(&[db, model]).is_err());
        let set = load(&[db, model, ("LOCAL_AI_URL", "http://ollama:11434")]).unwrap();
        assert_eq!(
            set.ai.local.chat,
            Some(("http://ollama:11434".into(), "m".into()))
        );
        assert!(set.ai.local.embed.is_none());
        assert!(load(&[db, ("LOCAL_EMBED_MODEL", "e")]).is_err());
        let both = load(&[
            db,
            ("LOCAL_EMBED_MODEL", "e"),
            ("LOCAL_AI_URL", "http://o:1"),
        ]);
        assert_eq!(
            both.unwrap().ai.local.embed,
            Some(("http://o:1".into(), "e".into()))
        );
    }

    #[test]
    fn requires_a_database() {
        let missing = ConfigError::Missing("DATABASE_URL");
        assert_eq!(load(&[]).unwrap_err(), missing);
        assert_eq!(load(&[("DATABASE_URL", "")]).unwrap_err(), missing);
    }

    #[test]
    fn rejects_bad_values() {
        for (name, value) in [
            ("BIND_ADDR", "nope"),
            ("AI_DAILY_BUDGET_USD", "-1"),
            ("AI_MONTHLY_BUDGET_USD", "NaN"),
            ("PUBLIC_URL", "ftp://x"),
            ("SEARCH_URL", "nope"),
            ("ALLOWED_COUNTRIES", "Bangladesh"),
            ("DATABASE_MAX_CONNECTIONS", "0"),
            ("LOG_FORMAT", "xml"),
            ("REQUEST_TIMEOUT_SECONDS", "-1"),
        ] {
            let error = load(&[("DATABASE_URL", "postgres://x"), (name, value)]).unwrap_err();
            assert_eq!(error.to_string(), format!("{name} has an invalid value"));
        }
    }

    #[test]
    fn debug_output_hides_the_database_password() {
        let config = load(&[("DATABASE_URL", "postgres://u:hunter2@db/x")]).unwrap();
        assert!(!format!("{config:?}").contains("hunter2"));
    }
}
