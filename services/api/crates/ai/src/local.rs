//! AI that runs on our own machine: Ollama for chat, Piper for speaking and
//! whisper.cpp for hearing. Nothing here costs money per call.

use std::{collections::VecDeque, time::Duration};

use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use futures_util::{StreamExt, TryStreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ChatEvent, ChatProvider, ChatRequest, ChatStream, EmbeddingProvider, Finish, HearingProvider,
    ProviderError, Role, SpeechProvider, Usage,
};

const MAX_LINE_BYTES: usize = 1024 * 1024;

fn client() -> Result<reqwest::Client, ProviderError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| ProviderError::Unavailable)
}

fn address(base: &str, path: &str) -> String {
    format!("{}{path}", base.trim_end_matches('/'))
}

/// Loading a model from disk takes seconds, so it stays in memory between questions.
const KEEP_LOADED: &str = "24h";

pub struct Ollama {
    client: reqwest::Client,
    url: String,
    model: String,
    context_tokens: u32,
}

impl Ollama {
    /// `context_tokens` must match the database row of the model.
    pub fn new(base: &str, model: &str, context_tokens: u32) -> Result<Self, ProviderError> {
        Ok(Self {
            client: client()?,
            url: address(base, "/api/chat"),
            model: model.to_owned(),
            context_tokens,
        })
    }

    fn body(&self, request: &ChatRequest) -> Value {
        let mut messages = vec![json!({"role": "system", "content": request.system})];
        messages.extend(request.messages.iter().map(|message| {
            let role = match message.role {
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            json!({"role": role, "content": message.text})
        }));
        json!({
            "model": self.model,
            "messages": messages,
            "stream": true,
            // Thinking would make people wait too long without a graphics card.
            "think": false,
            "keep_alive": KEEP_LOADED,
            "options": {
                "num_ctx": self.context_tokens,
                "num_predict": request.max_output_tokens,
            },
        })
    }
}

#[async_trait]
impl ChatProvider for Ollama {
    async fn stream(&self, request: ChatRequest) -> Result<ChatStream, ProviderError> {
        let call = self.client.post(&self.url).json(&self.body(&request));
        // Ollama answers only after it has read the whole prompt. Waiting inside
        // the stream lets the caller keep its lease alive meanwhile.
        let events = stream::once(async move {
            let response = call.send().await.map_err(|_| ProviderError::Unavailable)?;
            if !response.status().is_success() {
                return Err(match response.status().as_u16() {
                    429 | 503 => ProviderError::RateLimited,
                    500..=599 => ProviderError::Unavailable,
                    _ => ProviderError::InvalidRequest,
                });
            }
            Ok(read(response))
        })
        .try_flatten();
        Ok(events.boxed())
    }
}

fn read(response: reqwest::Response) -> ChatStream {
    let mut buffer: Vec<u8> = Vec::new();
    let mut finished = false;
    response
        .bytes_stream()
        .map(Some)
        // Marks the end, so a cut stream is noticed.
        .chain(stream::once(async { None }))
        .map(move |chunk| {
            let mut out = VecDeque::new();
            match chunk {
                Some(Ok(bytes)) => {
                    buffer.extend_from_slice(&bytes);
                    while let Some(end) = buffer.iter().position(|byte| *byte == b'\n') {
                        let line: Vec<u8> = buffer.drain(..=end).collect();
                        if !finished {
                            finished = read_line(&line, &mut out);
                        }
                    }
                    if buffer.len() > MAX_LINE_BYTES {
                        out.push_back(Err(ProviderError::Protocol));
                    }
                }
                _ if finished => {}
                _ => out.push_back(Err(ProviderError::Unavailable)),
            }
            out
        })
        .flat_map(stream::iter)
        .boxed()
}

#[derive(Deserialize)]
struct Line {
    message: Option<LineMessage>,
    #[serde(default)]
    done: bool,
    done_reason: Option<String>,
    #[serde(default)]
    prompt_eval_count: u64,
    #[serde(default)]
    eval_count: u64,
    error: Option<String>,
}

#[derive(Deserialize)]
struct LineMessage {
    #[serde(default)]
    content: String,
}

/// True when the answer has ended.
fn read_line(line: &[u8], out: &mut VecDeque<Result<ChatEvent, ProviderError>>) -> bool {
    let Ok(line) = serde_json::from_slice::<Line>(line) else {
        out.push_back(Err(ProviderError::Protocol));
        return true;
    };
    if line.error.is_some() {
        out.push_back(Err(ProviderError::Unavailable));
        return true;
    }
    if let Some(message) = line.message.filter(|message| !message.content.is_empty()) {
        out.push_back(Ok(ChatEvent::Text(message.content)));
    }
    if line.done {
        out.push_back(Ok(ChatEvent::Usage(Usage {
            input_tokens: line.prompt_eval_count,
            output_tokens: line.eval_count,
            ..Usage::default()
        })));
        out.push_back(Ok(ChatEvent::Finished(
            if line.done_reason.as_deref() == Some("length") {
                Finish::OutputLimit
            } else {
                Finish::Complete
            },
        )));
    }
    line.done
}

/// Turns text into vectors with an Ollama embedding model.
pub struct OllamaEmbed {
    client: reqwest::Client,
    url: String,
    model: String,
}

impl OllamaEmbed {
    pub fn new(base: &str, model: &str) -> Result<Self, ProviderError> {
        Ok(Self {
            client: client()?,
            url: address(base, "/api/embed"),
            model: model.to_owned(),
        })
    }
}

#[derive(Deserialize)]
struct Embedded {
    embeddings: Vec<Vec<f32>>,
}

#[async_trait]
impl EmbeddingProvider for OllamaEmbed {
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, ProviderError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let response = self
            .client
            .post(&self.url)
            .timeout(Duration::from_secs(60))
            .json(&json!({"model": self.model, "input": texts, "keep_alive": KEEP_LOADED}))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            return Err(ProviderError::Unavailable);
        }
        let reply: Embedded = response.json().await.map_err(|_| ProviderError::Protocol)?;
        if reply.embeddings.len() != texts.len() {
            return Err(ProviderError::Protocol);
        }
        Ok(reply.embeddings.into_iter().map(unit).collect())
    }
}

fn unit(mut vector: Vec<f32>) -> Vec<f32> {
    let length = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > 0.0 {
        vector.iter_mut().for_each(|x| *x /= length);
    }
    vector
}

const BANGLA_VOICE: &str = "bn_BD-google-medium";
const ENGLISH_VOICE: &str = "en_US-lessac-medium";

pub struct Piper {
    client: reqwest::Client,
    url: String,
}

impl Piper {
    pub fn new(base: &str) -> Result<Self, ProviderError> {
        Ok(Self {
            client: client()?,
            url: address(base, "/synthesize"),
        })
    }
}

#[async_trait]
impl SpeechProvider for Piper {
    async fn speak(&self, text: &str) -> Result<String, ProviderError> {
        let is_bangla = text.chars().any(|c| ('\u{980}'..='\u{9ff}').contains(&c));
        let voice = if is_bangla {
            BANGLA_VOICE
        } else {
            ENGLISH_VOICE
        };
        let response = self
            .client
            .post(&self.url)
            .json(&json!({"text": text, "voice": voice}))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            return Err(ProviderError::Unavailable);
        }
        let wav = response
            .bytes()
            .await
            .map_err(|_| ProviderError::Protocol)?;
        if !wav.starts_with(b"RIFF") {
            return Err(ProviderError::Protocol);
        }
        Ok(STANDARD.encode(wav))
    }
}

pub struct Whisper {
    client: reqwest::Client,
    url: String,
}

impl Whisper {
    pub fn new(base: &str) -> Result<Self, ProviderError> {
        Ok(Self {
            client: client()?,
            url: address(base, "/inference"),
        })
    }
}

#[derive(Deserialize)]
struct Heard {
    text: String,
}

#[async_trait]
impl HearingProvider for Whisper {
    async fn hear(&self, audio: Vec<u8>, language: &str) -> Result<String, ProviderError> {
        let file = reqwest::multipart::Part::bytes(audio).file_name("sound");
        let form = reqwest::multipart::Form::new()
            .part("file", file)
            .text("language", language.to_owned())
            .text("response_format", "json")
            .text("temperature", "0");
        let response = self
            .client
            .post(&self.url)
            .multipart(form)
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        match response.status().as_u16() {
            200 => {}
            400..=499 => return Err(ProviderError::InvalidRequest),
            _ => return Err(ProviderError::Unavailable),
        }
        let heard: Heard = response.json().await.map_err(|_| ProviderError::Protocol)?;
        Ok(heard.text.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}
