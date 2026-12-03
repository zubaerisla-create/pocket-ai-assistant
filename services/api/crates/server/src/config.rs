//! Settings from environment variables. Nothing else reads the environment.

use std::{net::SocketAddr, str::FromStr, time::Duration};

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

#[derive(Debug)]
pub struct Config {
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
    use super::*;

    fn load(vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| {
            vars.iter()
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
    fn requires_a_database() {
        let missing = ConfigError::Missing("DATABASE_URL");
        assert_eq!(load(&[]).unwrap_err(), missing);
        assert_eq!(load(&[("DATABASE_URL", "")]).unwrap_err(), missing);
    }

    #[test]
    fn rejects_bad_values() {
        for (name, value) in [
            ("BIND_ADDR", "nope"),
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
