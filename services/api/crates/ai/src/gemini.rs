//! Google Gemini, through the Interactions API. `store` is always false, so
//! Google does not keep the conversation for us.

use std::time::Duration;

use async_trait::async_trait;
use futures_util::{StreamExt, stream};
use reqwest::header::HeaderValue;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ChatEvent, ChatProvider, ChatRequest, ChatStream, Finish, ModelLister, ProviderError,
    RemoteModel, Role, SpeechProvider, Usage, chat_model, sse::Decoder, status_error,
};

const BASE_URL: &str = "https://generativelanguage.googleapis.com";

pub struct Gemini {
    client: reqwest::Client,
    key: HeaderValue,
    base_url: String,
}

impl Gemini {
    pub fn new(key: &SecretString) -> Result<Self, ProviderError> {
        Self::with_base_url(key, BASE_URL)
    }

    pub fn with_base_url(key: &SecretString, base_url: &str) -> Result<Self, ProviderError> {
        let mut key =
            HeaderValue::from_str(key.expose_secret().trim()).map_err(|_| ProviderError::Auth)?;
        key.set_sensitive(true);
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            // Never send our key to another address.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ProviderError::Unavailable)?;
        Ok(Self {
            client,
            key,
            base_url: base_url.to_owned(),
        })
    }
}

const SPEECH_MODEL: &str = "gemini-3.8-flash-lite-tts";
const SPEECH_VOICE: &str = "Kore";

#[async_trait]
impl SpeechProvider for Gemini {
    async fn speak(&self, text: &str) -> Result<String, ProviderError> {
        let response = self
            .client
            .post(format!(
                "{}/v1beta/models/{SPEECH_MODEL}:generateContent",
                self.base_url
            ))
            .header("x-goog-api-key", self.key.clone())
            .json(&json!({
                "contents": [{"parts": [{"text": text}]}],
                "generationConfig": {
                    "responseModalities": ["AUDIO"],
                    "speechConfig": {"voiceConfig": {"prebuiltVoiceConfig": {"voiceName": SPEECH_VOICE}}},
                },
            }))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            return Err(status_error(response.status()));
        }
        let body: Value = response.json().await.map_err(|_| ProviderError::Protocol)?;
        let audio = &body["candidates"][0]["content"]["parts"][0]["inlineData"];
        match (audio["mimeType"].as_str(), audio["data"].as_str()) {
            (Some("audio/wav"), Some(data)) => Ok(data.to_owned()),
            _ => Err(ProviderError::Protocol),
        }
    }
}

#[async_trait]
impl ModelLister for Gemini {
    async fn models(&self) -> Result<Vec<RemoteModel>, ProviderError> {
        let response = self
            .client
            .get(format!("{}/v1beta/models?pageSize=1000", self.base_url))
            .header("x-goog-api-key", self.key.clone())
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            return Err(status_error(response.status()));
        }
        let body: Value = response.json().await.map_err(|_| ProviderError::Protocol)?;
        let list = body["models"].as_array().ok_or(ProviderError::Protocol)?;
        Ok(list
            .iter()
            .filter(|model| {
                model["supportedGenerationMethods"]
                    .as_array()
                    .is_some_and(|ways| ways.iter().any(|way| way == "generateContent"))
            })
            .filter_map(|model| {
                let id = model["name"].as_str()?.strip_prefix("models/")?;
                chat_model(id).then(|| RemoteModel {
                    id: id.to_owned(),
                    name: model["displayName"].as_str().unwrap_or(id).to_owned(),
                })
            })
            .collect())
    }
}

#[async_trait]
impl ChatProvider for Gemini {
    async fn stream(&self, request: ChatRequest) -> Result<ChatStream, ProviderError> {
        let response = self
            .client
            .post(format!("{}/v1beta/interactions", self.base_url))
            .header("x-goog-api-key", self.key.clone())
            .json(&body(&request))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            return Err(status_error(response.status()));
        }

        let mut decoder = Decoder::default();
        let mut reader = Reader::default();
        let events = response
            .bytes_stream()
            .map(Some)
            // Marks the end, so a cut stream is noticed.
            .chain(stream::once(async { None }))
            .map(move |chunk| match chunk {
                Some(Ok(bytes)) => match decoder.push(&bytes) {
                    Ok(events) => reader.read(&events),
                    Err(error) => vec![Err(error)],
                },
                Some(Err(_)) => vec![Err(ProviderError::Unavailable)],
                None if reader.finished => Vec::new(),
                None => vec![Err(ProviderError::Unavailable)],
            })
            .flat_map(stream::iter);
        Ok(events.boxed())
    }
}

fn body(request: &ChatRequest) -> Value {
    let mut input = Vec::new();
    for message in &request.messages {
        if let Some(Value::Array(steps)) = &message.provider_state {
            input.extend(steps.iter().cloned());
        }
        let kind = match message.role {
            Role::User => "user_input",
            Role::Assistant => "model_output",
        };
        input.push(json!({"type": kind, "content": [{"type": "text", "text": message.text}]}));
    }
    json!({
        "model": request.model,
        "store": false,
        "stream": true,
        "system_instruction": request.system,
        "generation_config": {
            "max_output_tokens": request.max_output_tokens,
            "thinking_level": "low",
        },
        "input": input,
    })
}

#[derive(Deserialize)]
#[serde(tag = "event_type")]
enum Event {
    #[serde(rename = "step.delta")]
    Delta { delta: Delta },
    #[serde(rename = "interaction.completed")]
    Completed { interaction: Interaction },
    #[serde(rename = "error")]
    Error { error: ErrorInfo },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Delta {
    Text {
        text: String,
    },
    ThoughtSignature {
        signature: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Interaction {
    status: String,
    usage: Option<RawUsage>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawUsage {
    total_input_tokens: u64,
    total_output_tokens: u64,
    total_thought_tokens: u64,
    total_cached_tokens: u64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ErrorInfo {
    // Text or a number, so it is read loosely.
    code: Value,
}

#[derive(Default)]
struct Reader {
    thoughts: Vec<Value>,
    finished: bool,
}

impl Reader {
    fn read(&mut self, events: &[String]) -> Vec<Result<ChatEvent, ProviderError>> {
        let mut out = Vec::new();
        for data in events {
            if self.finished || data == "[DONE]" {
                break;
            }
            match serde_json::from_str::<Event>(data) {
                Ok(event) => self.handle(event, &mut out),
                Err(_) => out.push(Err(ProviderError::Protocol)),
            }
        }
        out
    }

    fn handle(&mut self, event: Event, out: &mut Vec<Result<ChatEvent, ProviderError>>) {
        match event {
            Event::Delta {
                delta: Delta::Text { text },
            } => out.push(Ok(ChatEvent::Text(text))),
            Event::Delta {
                delta: Delta::ThoughtSignature { signature },
            } => self
                .thoughts
                .push(json!({"type": "thought", "signature": signature})),
            Event::Completed { interaction } => {
                self.finished = true;
                if let Some(usage) = interaction.usage {
                    out.push(Ok(ChatEvent::Usage(Usage {
                        input_tokens: usage.total_input_tokens,
                        cached_tokens: usage.total_cached_tokens,
                        output_tokens: usage.total_output_tokens,
                        reasoning_tokens: usage.total_thought_tokens,
                    })));
                }
                let finish = match interaction.status.as_str() {
                    "completed" => Ok(Finish::Complete),
                    "incomplete" => Ok(Finish::OutputLimit),
                    "failed" => Err(ProviderError::Unavailable),
                    _ => Err(ProviderError::Protocol),
                };
                if finish.is_ok() && !self.thoughts.is_empty() {
                    let steps = std::mem::take(&mut self.thoughts);
                    out.push(Ok(ChatEvent::ProviderState(Value::Array(steps))));
                }
                out.push(finish.map(ChatEvent::Finished));
            }
            Event::Error { error } => {
                self.finished = true;
                let code = error.code.to_string().to_lowercase();
                out.push(Err(
                    if code.contains("resource_exhausted")
                        || code.contains("rate")
                        || code.contains("429")
                    {
                        ProviderError::RateLimited
                    } else if code.contains("invalid") || code.contains("400") {
                        ProviderError::InvalidRequest
                    } else {
                        ProviderError::Unavailable
                    },
                ));
            }
            Event::Delta { .. } | Event::Other => {}
        }
    }
}
