use std::fmt::Write;

use sha2::{Digest, Sha256};

use crate::error::ApiError;

/// A random 256-bit token. It is shown once; only its hash is stored.
pub struct Token(String);

impl Token {
    pub fn generate() -> Result<Self, ApiError> {
        let mut bytes = [0_u8; 32];
        getrandom::fill(&mut bytes).map_err(ApiError::internal)?;
        Ok(Self(hex(&bytes)))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Tokens are random, so a fast hash is safe here. Passwords use Argon2id.
#[must_use]
pub fn hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// Tied to one session, so it needs no storage.
#[must_use]
pub fn csrf_for(session_token: &str) -> String {
    hex(&Sha256::digest(format!("csrf:{session_token}").as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_and_different() {
        let (a, b) = (Token::generate().unwrap(), Token::generate().unwrap());
        assert_eq!(a.as_str().len(), 64);
        assert_ne!(a.as_str(), b.as_str());
        assert_ne!(csrf_for(a.as_str()), csrf_for(b.as_str()));
    }
}
