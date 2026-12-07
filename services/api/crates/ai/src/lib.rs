//! Talks to AI providers. Knows nothing about users, HTTP handlers or the
//! database. Dropping a stream cancels the provider call.

pub mod anthropic;
pub mod azure;
pub mod fake;
pub mod gemini;
pub mod local;
pub mod openai;
mod sse;

use async_trait::async_trait;
use futures_util::stream::BoxStream;
use reqwest::StatusCode;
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
    #[error("the provider no longer offers this model")]
    ModelNotFound,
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

/// Voices in order: when one fails (its free characters are used up, or it is
/// down), the next speaks.
pub struct SpeechChain(pub Vec<std::sync::Arc<dyn SpeechProvider>>);

#[async_trait]
impl SpeechProvider for SpeechChain {
    async fn speak(&self, text: &str) -> Result<String, ProviderError> {
        let mut last = ProviderError::Unavailable;
        for voice in &self.0 {
            match voice.speak(text).await {
                Ok(audio) => return Ok(audio),
                Err(error) => last = error,
            }
        }
        Err(last)
    }
}

#[async_trait]
pub trait HearingProvider: Send + Sync {
    /// Turns recorded sound into text. `language` is a code such as "bn".
    async fn hear(&self, audio: Vec<u8>, language: &str) -> Result<String, ProviderError>;
}

/// A model a provider offers, as its list says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteModel {
    pub id: String,
    pub name: String,
}

#[async_trait]
pub trait ModelLister: Send + Sync {
    /// The chat models this key may use. Fails with `Auth` for a bad key.
    async fn models(&self) -> Result<Vec<RemoteModel>, ProviderError>;
}

/// Reads why a provider said no. A model it no longer offers is told apart,
/// so it can be hidden.
pub(crate) async fn refusal(response: reqwest::Response) -> ProviderError {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let lower = body.to_lowercase();
    let gone = lower.contains("model_not_found")
        || lower.contains("model not found")
        || (lower.contains("model") && lower.contains("does not exist"))
        || (lower.contains("model") && lower.contains("not_found_error"));
    if gone && (400..500).contains(&status.as_u16()) && status.as_u16() != 401 {
        return ProviderError::ModelNotFound;
    }
    let shown: String = body.chars().take(300).collect();
    tracing::warn!(status = status.as_u16(), body = %shown, "the AI company said no");
    status_error(status)
}

pub(crate) fn status_error(status: StatusCode) -> ProviderError {
    match status.as_u16() {
        401 | 403 => ProviderError::Auth,
        429 => ProviderError::RateLimited,
        408 | 500..=599 => ProviderError::Unavailable,
        400..=499 => ProviderError::InvalidRequest,
        _ => ProviderError::Protocol,
    }
}

/// Lists mix in models for pictures, sound and search; only chat models are kept.
pub(crate) fn chat_model(id: &str) -> bool {
    const NOT_CHAT: &[&str] = &[
        "embed",
        "embedding",
        "tts",
        "whisper",
        "transcribe",
        "audio",
        "realtime",
        "dall-e",
        "image",
        "moderation",
        "davinci",
        "babbage",
        "search",
        "rerank",
        "guard",
        "ocr",
        "sora",
        "imagen",
        "veo",
        "computer-use",
    ];
    let id = id.to_lowercase();
    !NOT_CHAT.iter().any(|word| id.contains(word))
}
