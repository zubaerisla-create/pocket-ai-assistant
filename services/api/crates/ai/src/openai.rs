//! Any service that speaks OpenAI's chat completions format: OpenAI itself,
//! xAI (Grok), DeepSeek, Mistral, Groq, OpenRouter and others. Only the base
//! address and a few details differ.

use std::time::Duration;

use async_trait::async_trait;
use futures_util::{StreamExt, stream};
use reqwest::header::HeaderValue;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ChatEvent, ChatProvider, ChatRequest, ChatStream, Finish, ModelLister, ProviderError,
    RemoteModel, Role, Usage, chat_model, refusal, sse::Decoder, status_error,
};

/// How a service differs from OpenAI.
#[derive(Debug, Clone, Copy)]
pub struct Dialect {
    /// OpenAI's newer models refuse `max_tokens`; most others only know it.
    pub max_tokens_field: &'static str,
    /// Asks for token counts at the end of the stream.
    pub usage_option: bool,
}

impl Dialect {
    pub const OPENAI: Self = Self {
        max_tokens_field: "max_completion_tokens",
        usage_option: true,
    };
    pub const COMMON: Self = Self {
        max_tokens_field: "max_tokens",
        usage_option: true,
    };
    /// Refuses fields it does not know, and sends token counts anyway.
    pub const STRICT: Self = Self {
        max_tokens_field: "max_tokens",
        usage_option: false,
    };
}

/// Where a service lists its models, when not at OpenAI's `/models`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListFormat {
    /// `{"data": [{"id": …}]}`
    OpenAi,
    /// `{"models": [{"name": …}]}`
    Cohere,
    /// `{"result": [{"name": …}]}`
    Cloudflare,
}

pub struct OpenAiCompatible {
    client: reqwest::Client,
    key: HeaderValue,
    base_url: String,
    dialect: Dialect,
    list: (String, ListFormat),
}

impl OpenAiCompatible {
    /// `base_url` ends before `/chat/completions`, such as `https://api.openai.com/v1`.
    pub fn new(
        key: &SecretString,
        base_url: &str,
        dialect: Dialect,
    ) -> Result<Self, ProviderError> {
        let mut key = HeaderValue::from_str(&format!("Bearer {}", key.expose_secret().trim()))
            .map_err(|_| ProviderError::Auth)?;
        key.set_sensitive(true);
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            // Never send our key to another address.
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ProviderError::Unavailable)?;
        let base_url = base_url.trim_end_matches('/').to_owned();
        Ok(Self {
            client,
            key,
            list: (format!("{base_url}/models"), ListFormat::OpenAi),
            base_url,
            dialect,
        })
    }

    /// For a service that lists its models elsewhere.
    #[must_use]
    pub fn with_model_list(mut self, url: &str, format: ListFormat) -> Self {
        self.list = (url.to_owned(), format);
        self
    }
}

#[async_trait]
impl ModelLister for OpenAiCompatible {
    async fn models(&self) -> Result<Vec<RemoteModel>, ProviderError> {
        let response = self
            .client
            .get(&self.list.0)
            .header("authorization", self.key.clone())
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| ProviderError::Unavailable)?;
        if !response.status().is_success() {
            return Err(status_error(response.status()));
        }
        let body: Value = response.json().await.map_err(|_| ProviderError::Protocol)?;
        let (field, id_field) = match self.list.1 {
            ListFormat::OpenAi => ("data", "id"),
            ListFormat::Cohere => ("models", "name"),
            ListFormat::Cloudflare => ("result", "name"),
        };
        let list = body[field].as_array().ok_or(ProviderError::Protocol)?;
        let mut models: Vec<RemoteModel> = list
            .iter()
            .filter_map(|model| {
                let id = model[id_field].as_str()?;
                chat_model(id).then(|| RemoteModel {
                    id: id.to_owned(),
                    name: model["display_name"]
                        .as_str()
                        .or_else(|| model["name"].as_str())
                        .unwrap_or(id)
                        .to_owned(),
                })
            })
            .collect();
        models.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(models)
    }
}

#[async_trait]
impl ChatProvider for OpenAiCompatible {
    async fn stream(&self, request: ChatRequest) -> Result<ChatStream, ProviderError> {
        let response = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .header("authorization", self.key.clone())
            .json(&body(&request, self.dialect))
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
                None => reader.end(),
            })
            .flat_map(stream::iter);
        Ok(events.boxed())
    }
}

fn body(request: &ChatRequest, dialect: Dialect) -> Value {
    let mut messages = vec![json!({"role": "system", "content": request.system})];
    for message in &request.messages {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
        };
        messages.push(json!({"role": role, "content": message.text}));
    }
    let mut body = json!({
        "model": request.model,
        "messages": messages,
        "stream": true,
    });
    body[dialect.max_tokens_field] = json!(request.max_output_tokens);
    if dialect.usage_option {
        body["stream_options"] = json!({"include_usage": true});
    }
    body
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<RawUsage>,
    error: Option<Value>,
}

#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct Delta {
    content: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawUsage {
    prompt_tokens: u64,
    completion_tokens: u64,
    prompt_tokens_details: Option<CachedDetails>,
    completion_tokens_details: Option<ReasoningDetails>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CachedDetails {
    cached_tokens: u64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ReasoningDetails {
    reasoning_tokens: u64,
}

#[derive(Default)]
struct Reader {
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
            if data == "[DONE]" {
                out.extend(self.end());
                break;
            }
            match serde_json::from_str::<Chunk>(data) {
                Ok(chunk) => self.handle(chunk, &mut out),
                Err(_) => out.push(Err(ProviderError::Protocol)),
            }
        }
        out
    }

    fn handle(&mut self, chunk: Chunk, out: &mut Vec<Result<ChatEvent, ProviderError>>) {
        if let Some(error) = chunk.error {
            self.finished = true;
            let text = error.to_string().to_lowercase();
            out.push(Err(if text.contains("rate") || text.contains("429") {
                ProviderError::RateLimited
            } else {
                ProviderError::Unavailable
            }));
            return;
        }
        for choice in chunk.choices {
            if let Some(text) = choice.delta.content
                && !text.is_empty()
            {
                out.push(Ok(ChatEvent::Text(text)));
            }
            if let Some(reason) = choice.finish_reason {
                self.finish = Some(if reason == "length" {
                    Finish::OutputLimit
                } else {
                    Finish::Complete
                });
            }
        }
        if let Some(usage) = chunk.usage {
            let reasoning = usage
                .completion_tokens_details
                .map_or(0, |details| details.reasoning_tokens);
            out.push(Ok(ChatEvent::Usage(Usage {
                input_tokens: usage.prompt_tokens,
                cached_tokens: usage
                    .prompt_tokens_details
                    .map_or(0, |details| details.cached_tokens),
                output_tokens: usage.completion_tokens.saturating_sub(reasoning),
                reasoning_tokens: reasoning,
            })));
        }
    }

    /// The stream ended: good only if the model said why it stopped.
    fn end(&mut self) -> Vec<Result<ChatEvent, ProviderError>> {
        if self.finished {
            return Vec::new();
        }
        self.finished = true;
        match self.finish {
            Some(finish) => vec![Ok(ChatEvent::Finished(finish))],
            None => vec![Err(ProviderError::Unavailable)],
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

    fn request() -> ChatRequest {
        ChatRequest {
            model: "gpt-test".to_owned(),
            system: "Be short.".to_owned(),
            messages: vec![Message {
                role: Role::User,
                text: "Hi".to_owned(),
                provider_state: None,
            }],
            max_output_tokens: 100,
        }
    }

    #[tokio::test]
    async fn streams_text_usage_and_the_end() {
        let server = MockServer::start().await;
        let sse = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}\n\n\
                   data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n\
                   data: {\"choices\":[{\"delta\":{\"content\":\"lo\"},\"finish_reason\":\"stop\"}]}\n\n\
                   data: {\"choices\":[],\"usage\":{\"prompt_tokens\":9,\"completion_tokens\":5,\
                   \"completion_tokens_details\":{\"reasoning_tokens\":2}}}\n\n\
                   data: [DONE]\n\n";
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(header("authorization", "Bearer k"))
            .and(body_partial_json(json!({
                "model": "gpt-test",
                "max_completion_tokens": 100,
                "messages": [{"role": "system", "content": "Be short."}, {"role": "user", "content": "Hi"}],
            })))
            .respond_with(ResponseTemplate::new(200).set_body_raw(sse, "text/event-stream"))
            .mount(&server)
            .await;
        let provider = OpenAiCompatible::new(
            &SecretString::from("k"),
            &format!("{}/v1", server.uri()),
            Dialect::OPENAI,
        )
        .unwrap();
        let events: Vec<_> = provider.stream(request()).await.unwrap().collect().await;
        assert_eq!(
            events,
            vec![
                Ok(ChatEvent::Text("Hel".to_owned())),
                Ok(ChatEvent::Text("lo".to_owned())),
                Ok(ChatEvent::Usage(Usage {
                    input_tokens: 9,
                    cached_tokens: 0,
                    output_tokens: 3,
                    reasoning_tokens: 2,
                })),
                Ok(ChatEvent::Finished(Finish::Complete)),
            ]
        );
    }

    #[tokio::test]
    async fn a_cut_stream_is_an_error_and_a_bad_key_is_auth() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
                "text/event-stream",
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let provider =
            OpenAiCompatible::new(&SecretString::from("k"), &server.uri(), Dialect::COMMON)
                .unwrap();
        let events: Vec<_> = provider.stream(request()).await.unwrap().collect().await;
        assert_eq!(events.last(), Some(&Err(ProviderError::Unavailable)));
        assert_eq!(provider.models().await, Err(ProviderError::Auth));
    }

    #[tokio::test]
    async fn a_retired_model_is_told_apart() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(404).set_body_json(json!({"error": {
                "message": "The model `llama-3.3-70b-versatile` does not exist or you do not have access to it.",
                "type": "invalid_request_error", "code": "model_not_found"}})))
            .mount(&server)
            .await;
        let provider =
            OpenAiCompatible::new(&SecretString::from("k"), &server.uri(), Dialect::COMMON)
                .unwrap();
        assert_eq!(
            provider.stream(request()).await.err(),
            Some(ProviderError::ModelNotFound)
        );
    }

    #[tokio::test]
    async fn reads_cohere_and_cloudflare_lists() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/cohere"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                json!({"models": [{"name": "command-a-03-2025"}, {"name": "embed-v4.0"}]}),
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/cf"))
            .respond_with(ResponseTemplate::new(200).set_body_json(
                json!({"success": true, "result": [{"name": "@cf/openai/gpt-oss-120b"}]}),
            ))
            .mount(&server)
            .await;
        let key = SecretString::from("k");
        let ids = |models: Vec<RemoteModel>| models.into_iter().map(|m| m.id).collect::<Vec<_>>();
        let cohere = OpenAiCompatible::new(&key, &server.uri(), Dialect::STRICT)
            .unwrap()
            .with_model_list(&format!("{}/cohere", server.uri()), ListFormat::Cohere);
        assert_eq!(ids(cohere.models().await.unwrap()), ["command-a-03-2025"]);
        let cloudflare = OpenAiCompatible::new(&key, &server.uri(), Dialect::STRICT)
            .unwrap()
            .with_model_list(&format!("{}/cf", server.uri()), ListFormat::Cloudflare);
        assert_eq!(
            ids(cloudflare.models().await.unwrap()),
            ["@cf/openai/gpt-oss-120b"]
        );
    }

    #[tokio::test]
    async fn lists_only_chat_models() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [
                {"id": "gpt-5"}, {"id": "text-embedding-3-small"}, {"id": "dall-e-3"},
                {"id": "deepseek-chat"}, {"id": "whisper-1"}, {"id": "gpt-4o-mini-tts"},
            ]})))
            .mount(&server)
            .await;
        let provider =
            OpenAiCompatible::new(&SecretString::from("k"), &server.uri(), Dialect::COMMON)
                .unwrap();
        let ids: Vec<String> = provider
            .models()
            .await
            .unwrap()
            .into_iter()
            .map(|model| model.id)
            .collect();
        assert_eq!(ids, ["deepseek-chat", "gpt-5"]);
    }
}
