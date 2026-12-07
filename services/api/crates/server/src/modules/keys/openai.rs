//! The same answers as the app, in OpenAI's chat format, so most AI tools and
//! libraries can use the assistant: set the base address to
//! `https://<site>/api/v1/openai` and the API key to a key from Settings.
//! Research, memory, learning and limits all work as in the app.

use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::State,
    http::{HeaderName, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{Value, json};
use utoipa::ToSchema;
use uuid::Uuid;

use super::KeyUser;
use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::{
        auth::limiter::Rule,
        conversations::service::{self as conversations, PathMessage},
        generation::{
            live::{Live, LiveEvent},
            service::{MAX_MESSAGE_CHARS, Send},
        },
    },
    state::AppState,
};

/// The model name other apps see.
const MODEL_NAME: &str = "pocket";
const MAX_APP_RULES_CHARS: usize = 4000;
const MAX_HISTORY_MESSAGES: usize = 40;
/// Spaces sent while waiting keep proxies from closing a quiet connection.
const WAITING_SPACE: Duration = Duration::from_secs(10);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/openai/models", get(openai_models))
        .route("/openai/chat/completions", post(chat_completions))
}

#[derive(Deserialize, ToSchema)]
pub struct CompletionRequest {
    /// Ignored: the assistant picks its own model.
    #[serde(default)]
    #[allow(dead_code)]
    model: Option<String>,
    messages: Vec<ChatMessageIn>,
    #[serde(default)]
    stream: bool,
    /// Searches the internet even for questions that do not need it.
    #[serde(default)]
    web_search: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct ChatMessageIn {
    /// "system", "user" or "assistant".
    role: String,
    /// Text, or a list of parts such as `{"type": "text", "text": "Hi"}`.
    #[schema(value_type = Object)]
    content: Value,
}

#[utoipa::path(get, path = "/api/v1/openai/models",
    responses((status = 200, body = Object), (status = 401, body = ErrorBody)))]
pub async fn openai_models(user: KeyUser) -> Json<Value> {
    let _ = user.id;
    Json(json!({
        "object": "list",
        "data": [{"id": MODEL_NAME, "object": "model", "created": 0, "owned_by": "pocket"}],
    }))
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

#[utoipa::path(post, path = "/api/v1/openai/chat/completions", request_body = CompletionRequest,
    responses((status = 200, body = Object), (status = 401, body = ErrorBody),
              (status = 429, body = ErrorBody)))]
pub async fn chat_completions(
    State(state): State<AppState>,
    user: KeyUser,
    JsonBody(body): JsonBody<CompletionRequest>,
) -> Result<Response, ApiError> {
    if !user.email_verified {
        return Err(ApiError::EmailNotVerified);
    }
    let mut rules = Vec::new();
    let mut talk = Vec::new();
    for message in &body.messages {
        let text = text_of(&message.content).replace('\0', "");
        match message.role.as_str() {
            "system" | "developer" => rules.push(text),
            "user" | "assistant" => talk.push((message.role.clone(), text)),
            _ => {}
        }
    }
    let Some((role, question)) = talk.pop() else {
        return Err(ApiError::BadRequest);
    };
    let question = question.trim().to_owned();
    if role != "user" || question.is_empty() {
        return Err(ApiError::BadRequest);
    }
    if question.chars().count() > MAX_MESSAGE_CHARS {
        return Err(ApiError::MessageTooLong);
    }
    let app_rules = rules
        .join("\n")
        .trim()
        .chars()
        .take(MAX_APP_RULES_CHARS)
        .collect::<String>();
    let skip = talk.len().saturating_sub(MAX_HISTORY_MESSAGES);
    let history = talk
        .into_iter()
        .skip(skip)
        .filter(|(_, text)| !text.trim().is_empty())
        .map(|(role, text)| PathMessage {
            role,
            text,
            model_id: None,
            provider_state: None,
        })
        .collect();
    state
        .limiter
        .check(Rule::SEND_MESSAGE, &user.id.to_string())?;
    let model_id = state
        .catalog
        .available(user.id)
        .await?
        .first()
        .map(|model| model.id)
        .ok_or(ApiError::ModelNotAvailable)?;
    let conversation = conversations::create_for(&state.pool, user.id, true).await?;
    let key = Uuid::now_v7().to_string();
    let id = state
        .generation
        .send(Send {
            user_id: user.id,
            conversation_id: conversation.id,
            text: &question,
            use_news: body.web_search,
            spoken: false,
            model_id,
            idempotency_key: &key,
            history: Some(history),
            app_rules: (!app_rules.is_empty()).then_some(app_rules),
        })
        .await?;
    let live = state.generation.live(id).ok_or(ApiError::Internal)?;
    let name = format!("chatcmpl-{id}");
    Ok(if body.stream {
        stream(live, name)
    } else {
        whole(state, live, id, name)
    })
}

fn chunk(name: &str, delta: &Value, finish: Option<&str>) -> Event {
    Event::default().data(
        json!({
            "id": name,
            "object": "chat.completion.chunk",
            "created": Utc::now().timestamp(),
            "model": MODEL_NAME,
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
        })
        .to_string(),
    )
}

fn finish_reason(event: &LiveEvent) -> &'static str {
    match event {
        LiveEvent::Completed {
            finish_reason: "output_limit",
        } => "length",
        _ => "stop",
    }
}

/// Server-sent events, as OpenAI sends them.
fn stream(live: Arc<Live>, name: String) -> Response {
    let events = async_stream::stream! {
        yield Ok::<_, Infallible>(chunk(&name, &json!({"role": "assistant", "content": ""}), None));
        let mut changes = live.subscribe();
        let mut seen = 0;
        loop {
            changes.mark_unchanged();
            for event in live.since(seen) {
                seen += 1;
                match &event {
                    LiveEvent::Delta { text } => {
                        yield Ok(chunk(&name, &json!({"content": text}), None));
                    }
                    LiveEvent::Error { code, message, .. } => {
                        yield Ok(Event::default().data(
                            json!({"error": {"code": code, "message": message}}).to_string(),
                        ));
                        yield Ok(Event::default().data("[DONE]"));
                        return;
                    }
                    LiveEvent::Completed { .. } | LiveEvent::Cancelled {} => {
                        yield Ok(chunk(&name, &json!({}), Some(finish_reason(&event))));
                        yield Ok(Event::default().data("[DONE]"));
                        return;
                    }
                    _ => {}
                }
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    };
    (
        [(HeaderName::from_static("x-accel-buffering"), "no")],
        Sse::new(events).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))),
    )
        .into_response()
}

/// One JSON answer. A local AI can take minutes, longer than the request time
/// limit, so the reply starts at once and spaces are sent while waiting;
/// JSON readers skip them.
fn whole(state: AppState, live: Arc<Live>, id: Uuid, name: String) -> Response {
    let body = async_stream::stream! {
        let mut changes = live.subscribe();
        let mut seen = 0;
        let mut text = String::new();
        let mut end = None;
        while end.is_none() {
            changes.mark_unchanged();
            for event in live.since(seen) {
                seen += 1;
                match event {
                    LiveEvent::Delta { text: more } => text.push_str(&more),
                    last if last.is_last() => end = Some(last),
                    _ => {}
                }
            }
            if end.is_some() {
                break;
            }
            tokio::select! {
                changed = changes.changed() => if changed.is_err() { break; },
                () = tokio::time::sleep(WAITING_SPACE) => {
                    yield Ok::<_, Infallible>(Bytes::from_static(b" "));
                }
            }
        }
        let reply = match end {
            Some(LiveEvent::Error { code, message, .. }) => {
                json!({"error": {"code": code, "message": message}})
            }
            Some(event) => {
                let used = usage(&state, id).await;
                json!({
                    "id": name,
                    "object": "chat.completion",
                    "created": Utc::now().timestamp(),
                    "model": MODEL_NAME,
                    "choices": [{
                        "index": 0,
                        "message": {"role": "assistant", "content": text},
                        "finish_reason": finish_reason(&event),
                    }],
                    "usage": used,
                })
            }
            None => json!({"error": {"code": "interrupted", "message": "The answer stopped early."}}),
        };
        yield Ok(Bytes::from(reply.to_string()));
    };
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        Body::from_stream(body),
    )
        .into_response()
}

/// Token counts of a finished answer. Saved just before its last event.
async fn usage(state: &AppState, id: Uuid) -> Value {
    let row = sqlx::query!(
        "SELECT input_tokens, output_tokens FROM usage_records WHERE generation_id = $1",
        id
    )
    .fetch_optional(&state.pool)
    .await
    .ok()
    .flatten();
    let (input, output) = row.map_or((0, 0), |row| (row.input_tokens, row.output_tokens));
    json!({"prompt_tokens": input, "completion_tokens": output, "total_tokens": input + output})
}
