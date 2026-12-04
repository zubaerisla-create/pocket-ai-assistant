//! Talks to AI providers. Knows nothing about users, HTTP handlers or the
//! database. Dropping a stream cancels the provider call.

pub mod fake;
pub mod gemini;
pub mod local;
mod sse;

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub role: Role,
    pub text: String,
    /// Data this same provider and model gave us earlier. Passed back unread.
    pub provider_state: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<Message>,
    pub max_output_tokens: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub input_tokens: u64,
    /// Part of `input_tokens`.
    pub cached_tokens: u64,
    /// Does not include `reasoning_tokens`.
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Complete,
    OutputLimit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChatEvent {
    Text(String),
    ProviderState(Value),
    Usage(Usage),
    Finished(Finish),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error("the provider is limiting us")]
    RateLimited,
    #[error("the provider is not available")]
    Unavailable,
    #[error("the provider refused the request")]
    InvalidRequest,
    #[error("the provider did not accept our key")]
    Auth,
    #[error("the provider sent something unexpected")]
    Protocol,
}

impl ProviderError {
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        matches!(self, Self::RateLimited | Self::Unavailable)
    }
}

pub type ChatStream = BoxStream<'static, Result<ChatEvent, ProviderError>>;

#[async_trait]
pub trait ChatProvider: Send + Sync {
    /// A good stream ends with exactly one `Finished`.
    async fn stream(&self, request: ChatRequest) -> Result<ChatStream, ProviderError>;
}

#[async_trait]
pub trait EmbeddingProvider: Send + Sync {
    /// One vector per text, in the same order. Vectors are scaled to length 1.
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, ProviderError>;
}

#[async_trait]
pub trait SpeechProvider: Send + Sync {
    /// Returns a WAV file in base64.
    async fn speak(&self, text: &str) -> Result<String, ProviderError>;
}

#[async_trait]
pub trait HearingProvider: Send + Sync {
    /// Turns recorded sound into text. `language` is a code such as "bn".
    async fn hear(&self, audio: Vec<u8>, language: &str) -> Result<String, ProviderError>;
}
