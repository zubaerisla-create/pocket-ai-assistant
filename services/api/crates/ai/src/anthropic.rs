//! Anthropic's Claude, through the Messages API.

use std::time::Duration;

use async_trait::async_trait;
use futures_util::{StreamExt, stream};
use reqwest::header::HeaderValue;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ChatEvent, ChatProvider, ChatRequest, ChatStream, Finish, ModelLister, ProviderError,
    RemoteModel, Role, Usage, refusal, sse::Decoder, status_error,
};

const BASE_URL: &str = "https://api.anthropic.com";
const VERSION: &str = "2023-06-01";

pub struct Anthropic {
    client: reqwest::Client,
    key: HeaderValue,
    base_url: String,
}

impl Anthropic {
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
            base_url: base_url.trim_end_matches('/').to_owned(),
        })
    }

    fn request(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        builder
            .header("x-api-key", self.key.clone())
            .header("anthropic-version", VERSION)
    }
}

#[async_trait]
impl ModelLister for Anthropic {
    async fn models(&self) -> Result<Vec<RemoteModel>, ProviderError> {
        let response = self
            .request(
                self.client
                    .get(format!("{}/v1/models?limit=1000", self.base_url)),
            )
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            return Err(status_error(response.status()));
        }
        let body: Value = response.json().await.map_err(|_| ProviderError::Protocol)?;
        let list = body["data"].as_array().ok_or(ProviderError::Protocol)?;
        Ok(list
            .iter()
            .filter_map(|model| {
                let id = model["id"].as_str()?;
                Some(RemoteModel {
                    id: id.to_owned(),
                    name: model["display_name"].as_str().unwrap_or(id).to_owned(),
                })
            })
            .collect())
    }
}

#[async_trait]
impl ChatProvider for Anthropic {
    async fn stream(&self, request: ChatRequest) -> Result<ChatStream, ProviderError> {
        let response = self
            .request(self.client.post(format!("{}/v1/messages", self.base_url)))
            .json(&body(&request))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            return Err(refusal(response).await);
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

/// Claude wants turns that take turns, starting with the person, and no empty text.
fn body(request: &ChatRequest) -> Value {
    let mut turns: Vec<(Role, String)> = Vec::new();
    for message in &request.messages {
        if message.text.trim().is_empty() {
            continue;
        }
        match turns.last_mut() {
            Some((role, text)) if *role == message.role => {
                text.push_str("\n\n");
                text.push_str(&message.text);
            }
            None if message.role == Role::Assistant => {}
            _ => turns.push((message.role, message.text.clone())),
        }
    }
    let messages: Vec<Value> = turns
        .into_iter()
        .map(|(role, text)| {
            let role = match role {
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            json!({"role": role, "content": text})
        })
        .collect();
    json!({
        "model": request.model,
        "system": request.system,
        "messages": messages,
        "max_tokens": request.max_output_tokens,
        "stream": true,
    })
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    MessageStart {
        message: Started,
    },
    ContentBlockDelta {
        delta: Delta,
    },
    MessageDelta {
        delta: Stopped,
        usage: Option<RawUsage>,
    },
    MessageStop,
    Error {
        error: Value,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Started {
    usage: Option<RawUsage>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Delta {
    TextDelta {
        text: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Stopped {
    stop_reason: Option<String>,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(default)]
struct RawUsage {
    input_tokens: u64,
    output_tokens: u64,
    cache_read_input_tokens: u64,
    cache_creation_input_tokens: u64,
}

#[derive(Default)]
struct Reader {
    input: RawUsage,
    output_tokens: u64,
    finish: Option<Finish>,
    finished: bool,
}

impl Reader {
    fn read(&mut self, events: &[String]) -> Vec<Result<ChatEvent, ProviderError>> {
        let mut out = Vec::new();
        for data in events {
            if self.finished {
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
            Event::MessageStart { message } => {
                if let Some(usage) = message.usage {
                    self.input = usage;
                }
            }
            Event::ContentBlockDelta {
                delta: Delta::TextDelta { text },
            } => out.push(Ok(ChatEvent::Text(text))),
            Event::MessageDelta { delta, usage } => {
                if let Some(usage) = usage {
                    self.output_tokens = usage.output_tokens;
                }
                self.finish = Some(match delta.stop_reason.as_deref() {
                    Some("max_tokens") => Finish::OutputLimit,
                    _ => Finish::Complete,
                });
            }
            Event::MessageStop => {
                self.finished = true;
                // Input tokens here do not count cached ones; ours do.
                let cached = self.input.cache_read_input_tokens;
                out.push(Ok(ChatEvent::Usage(Usage {
                    input_tokens: self.input.input_tokens
                        + cached
                        + self.input.cache_creation_input_tokens,
                    cached_tokens: cached,
                    output_tokens: self.output_tokens,
                    reasoning_tokens: 0,
                })));
                out.push(Ok(ChatEvent::Finished(
                    self.finish.unwrap_or(Finish::Complete),
                )));
            }
            Event::Error { error } => {
                self.finished = true;
                let kind = error["type"].as_str().unwrap_or_default();
                out.push(Err(match kind {
                    "rate_limit_error" | "overloaded_error" => ProviderError::RateLimited,
                    "invalid_request_error" => ProviderError::InvalidRequest,
                    "authentication_error" | "permission_error" => ProviderError::Auth,
                    _ => ProviderError::Unavailable,
                }));
            }
            Event::ContentBlockDelta { .. } | Event::Other => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_partial_json, header, method, path},
    };

    use super::*;
    use crate::Message;

    fn message(role: Role, text: &str) -> Message {
        Message {
            role,
            text: text.to_owned(),
            provider_state: None,
        }
    }

    #[test]
    fn turns_take_turns() {
        let request = ChatRequest {
            model: "claude".to_owned(),
            system: "s".to_owned(),
            messages: vec![
                message(Role::Assistant, "Hello"),
                message(Role::User, "a"),
                message(Role::User, "b"),
                message(Role::Assistant, ""),
                message(Role::User, "c"),
            ],
            max_output_tokens: 10,
        };
        assert_eq!(
            body(&request)["messages"],
            json!([{"role": "user", "content": "a\n\nb\n\nc"}])
        );
    }

    #[tokio::test]
    async fn streams_text_usage_and_the_end() {
        let server = MockServer::start().await;
        let sse = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":10,\"cache_read_input_tokens\":5,\"output_tokens\":1}}}\n\n\
                   event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
                   event: ping\ndata: {\"type\":\"ping\"}\n\n\
                   event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi\"}}\n\n\
                   event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n\
                   event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"},\"usage\":{\"output_tokens\":7}}\n\n\
                   event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .and(header("x-api-key", "k"))
            .and(header("anthropic-version", VERSION))
            .and(body_partial_json(
                json!({"model": "claude", "system": "s", "max_tokens": 10}),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_raw(sse, "text/event-stream"))
            .mount(&server)
            .await;
        let provider = Anthropic::with_base_url(&SecretString::from("k"), &server.uri()).unwrap();
        let request = ChatRequest {
            model: "claude".to_owned(),
            system: "s".to_owned(),
            messages: vec![message(Role::User, "Hi")],
            max_output_tokens: 10,
        };
        let events: Vec<_> = provider.stream(request).await.unwrap().collect().await;
        assert_eq!(
            events,
            vec![
                Ok(ChatEvent::Text("Hi".to_owned())),
                Ok(ChatEvent::Usage(Usage {
                    input_tokens: 15,
                    cached_tokens: 5,
                    output_tokens: 7,
                    reasoning_tokens: 0,
                })),
                Ok(ChatEvent::Finished(Finish::OutputLimit)),
            ]
        );
    }
}
