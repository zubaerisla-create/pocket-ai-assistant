use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use crate::error::ApiError;

const PRUNE_AT: usize = 10_000;

#[derive(Clone, Copy)]
pub struct Rule {
    pub name: &'static str,
    pub max: u32,
    pub window: Duration,
}

const MINUTE: Duration = Duration::from_secs(60);

impl Rule {
    pub const LOGIN_ACCOUNT: Self = Self::new("login-account", 10, 15);
    pub const LOGIN_IP: Self = Self::new("login-ip", 30, 15);
    pub const REGISTER_IP: Self = Self::new("register-ip", 5, 60);
    pub const EMAIL_LINK: Self = Self::new("email-link", 3, 60);
    pub const EMAIL_LINK_IP: Self = Self::new("email-link-ip", 20, 60);
    pub const SEND_MESSAGE: Self = Self::new("send-message", 20, 1);
    pub const SPEECH: Self = Self::new("speech", 20, 1);
    pub const SPEECH_DAY: Self = Self::new("speech-day", 300, 24 * 60);
    pub const HEARING: Self = Self::new("hearing", 20, 1);
    pub const HEARING_DAY: Self = Self::new("hearing-day", 500, 24 * 60);
    pub const PASSWORD_CHECK: Self = Self::new("password-check", 10, 15);

    const fn new(name: &'static str, max: u32, minutes: u32) -> Self {
        Self {
            name,
            max,
            window: MINUTE.saturating_mul(minutes),
        }
    }
}

struct Entry {
    count: u32,
    resets_at: Instant,
}

/// Counts in this server's memory. A second server needs shared storage.
#[derive(Clone, Default)]
pub struct Limiter {
    entries: Arc<Mutex<HashMap<(&'static str, String), Entry>>>,
}

impl Limiter {
    pub fn check(&self, rule: Rule, key: &str) -> Result<(), ApiError> {
        let now = Instant::now();
        let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if entries.len() >= PRUNE_AT {
            entries.retain(|_, entry| entry.resets_at > now);
        }
        let entry = entries
            .entry((rule.name, key.to_lowercase()))
            .or_insert(Entry {
                count: 0,
                resets_at: now + rule.window,
            });
        if entry.resets_at <= now {
            entry.count = 0;
            entry.resets_at = now + rule.window;
        }
        if entry.count >= rule.max {
            let wait = entry.resets_at.saturating_duration_since(now);
            return Err(ApiError::TooManyRequests {
                retry_after_seconds: wait.as_secs() + 1,
            });
        }
        entry.count += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_the_limit_but_only_that_key() {
        let limiter = Limiter::default();
        for _ in 0..Rule::EMAIL_LINK.max {
            limiter.check(Rule::EMAIL_LINK, "A@x.com").unwrap();
        }
        assert!(limiter.check(Rule::EMAIL_LINK, "a@X.com").is_err());
        assert!(limiter.check(Rule::EMAIL_LINK, "b@x.com").is_ok());
    }
}
