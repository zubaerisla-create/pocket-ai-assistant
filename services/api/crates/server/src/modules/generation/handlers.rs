use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    live::{Live, LiveEvent},
    service::{GUEST_MESSAGE_LIMIT, GuestSend, MAX_MESSAGE_CHARS, Send, Status},
};
use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::{
        auth::{
            extract::{self, Client, CurrentUser},
            limiter::Rule,
            token,
        },
        conversations::service::PathMessage,
    },
    state::AppState,
    validate::Validator,
};

const MAX_GUEST_HISTORY: usize = 8;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/conversations/{id}/messages", post(send))
        .route("/generations/{id}", get(status))
        .route("/generations/{id}/events", get(events))
        .route("/generations/{id}/cancel", post(cancel))
        .route("/guest/status", get(guest_status))
        .route("/guest/messages", post(guest_send))
        .route("/guest/generations/{id}/cancel", post(guest_cancel))
}

#[derive(Deserialize, ToSchema)]
pub struct SendRequest {
    text: String,
    model_id: Uuid,
    /// Searches the internet for the AI, or adds today's headlines.
    #[serde(default)]
    use_news: bool,
    /// Live talk: the answer is read aloud, so it comes short and plain.
    #[serde(default)]
    spoken: bool,
}

#[derive(Serialize, ToSchema)]
pub struct GenerationStatus {
    id: Uuid,
    status: String,
    error_code: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct GuestStatus {
    pub used: i32,
    pub limit: i32,
}

#[derive(Deserialize, ToSchema)]
pub struct GuestTurn {
    /// "user" or "assistant".
    pub role: String,
    pub text: String,
}

#[derive(Deserialize, ToSchema)]
pub struct GuestSendRequest {
    text: String,
    model_id: Uuid,
    /// Searches the internet for the AI, or adds today's headlines.
    #[serde(default)]
    use_news: bool,
    /// Live talk: the answer is read aloud, so it comes short and plain.
    #[serde(default)]
    spoken: bool,
    /// Earlier messages in this browser session so the AI remembers the chat.
    #[serde(default)]
    history: Vec<GuestTurn>,
}

#[utoipa::path(post, path = "/api/v1/conversations/{id}/messages", params(("id" = Uuid, Path),
    ("Idempotency-Key" = String, Header)), request_body = SendRequest,
    responses((status = 200, content_type = "text/event-stream"),
              (status = 409, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn send(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(conversation_id): Path<Uuid>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<SendRequest>,
) -> Result<Response, ApiError> {
    if !user.email_verified {
        return Err(ApiError::EmailNotVerified);
    }
    let key = headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .filter(|key| (8..=100).contains(&key.len()))
        .ok_or(ApiError::BadRequest)?;
    let text = body.text.trim();
    let mut check = Validator::default();
    check.require(
        "text",
        !text.is_empty() && !text.contains('\0'),
        "Write a message.",
    );
    check.finish()?;
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(ApiError::MessageTooLong);
    }
    state
        .limiter
        .check(Rule::SEND_MESSAGE, &user.id.to_string())?;
    let id = state
        .generation
        .send(Send {
            user_id: user.id,
            conversation_id,
            text,
            use_news: body.use_news,
            spoken: body.spoken,
            model_id: body.model_id,
            idempotency_key: key,
            history: None,
            app_rules: None,
        })
        .await?;
    follow(&state, user.id, id, 0).await
}

#[utoipa::path(get, path = "/api/v1/generations/{id}", params(("id" = Uuid, Path)),
    responses((status = 200, body = GenerationStatus), (status = 404, body = ErrorBody)))]
pub async fn status(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<GenerationStatus>, ApiError> {
    let found = state.generation.status(user.id, id).await?;
    Ok(Json(GenerationStatus {
        id: found.id,
        status: found.status,
        error_code: found.error_code,
    }))
}

#[utoipa::path(get, path = "/api/v1/generations/{id}/events", params(("id" = Uuid, Path)),
    responses((status = 200, content_type = "text/event-stream"), (status = 404, body = ErrorBody)))]
pub async fn events(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let seen = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok()?.parse().ok())
        .unwrap_or(0);
    follow(&state, user.id, id, seen).await
}

#[utoipa::path(post, path = "/api/v1/generations/{id}/cancel", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn cancel(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.generation.cancel(user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/v1/guest/status",
    responses((status = 200, body = GuestStatus)))]
pub async fn guest_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<GuestStatus>, ApiError> {
    let used = match extract::cookie(&headers, state.settings.guest_cookie_name()) {
        Some(raw) => state.generation.guest_used(&token::hash(raw)).await?,
        None => 0,
    };
    Ok(Json(GuestStatus {
        used,
        limit: GUEST_MESSAGE_LIMIT,
    }))
}

#[utoipa::path(post, path = "/api/v1/guest/messages", request_body = GuestSendRequest,
    responses((status = 200, content_type = "text/event-stream"),
              (status = 403, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn guest_send(
    State(state): State<AppState>,
    client: Client,
    headers: HeaderMap,
    JsonBody(body): JsonBody<GuestSendRequest>,
) -> Result<Response, ApiError> {
    let text = body.text.trim();
    let mut check = Validator::default();
    check.require(
        "text",
        !text.is_empty() && !text.contains('\0'),
        "Write a message.",
    );
    check.finish()?;
    if text.chars().count() > MAX_MESSAGE_CHARS {
        return Err(ApiError::MessageTooLong);
    }
    state
        .limiter
        .check(Rule::SEND_MESSAGE, &format!("guest:{}", client.ip))?;

    let skip = body.history.len().saturating_sub(MAX_GUEST_HISTORY);
    let history = body
        .history
        .into_iter()
        .skip(skip)
        .filter_map(|turn| {
            let role = match turn.role.as_str() {
                "user" | "assistant" => turn.role,
                _ => return None,
            };
            let trimmed = turn.text.trim();
            if trimmed.is_empty()
                || trimmed.contains('\0')
                || trimmed.chars().count() > MAX_MESSAGE_CHARS
            {
                return None;
            }
            Some(PathMessage {
                role,
                text: trimmed.to_owned(),
                model_id: None,
                provider_state: None,
            })
        })
        .collect();

    let token_hash = extract::cookie(&headers, state.settings.guest_cookie_name()).map(token::hash);
    let started = state
        .generation
        .send_guest(GuestSend {
            token_hash,
            text,
            use_news: body.use_news,
            spoken: body.spoken,
            model_id: body.model_id,
            history,
        })
        .await?;

    let mut response = sse(live_events(started.live, 0));
    if let Some(raw_token) = started.new_token {
        let cookie = state.settings.guest_cookie(&raw_token);
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            response.headers_mut().append(header::SET_COOKIE, value);
        }
    }
    Ok(response)
}

#[utoipa::path(post, path = "/api/v1/guest/generations/{id}/cancel", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn guest_cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let raw =
        extract::cookie(&headers, state.settings.guest_cookie_name()).ok_or(ApiError::NotFound)?;
    state.generation.cancel_guest(&token::hash(raw), id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn follow(
    state: &AppState,
    user_id: Uuid,
    id: Uuid,
    seen: usize,
) -> Result<Response, ApiError> {
    // Taken first: if the answer ends in between, the saved copy is complete.
    let live = state.generation.live(id);
    let saved = state.generation.status(user_id, id).await?;
    Ok(match live {
        Some(live) => sse(live_events(live, seen)),
        None => sse(saved_events(saved)),
    })
}

fn sse(
    events: impl Stream<Item = Result<Event, Infallible>> + std::marker::Send + 'static,
) -> Response {
    (
        [(HeaderName::from_static("x-accel-buffering"), "no")],
        Sse::new(events).keep_alive(KeepAlive::new().interval(Duration::from_secs(15))),
    )
        .into_response()
}

fn to_sse(number: usize, event: &LiveEvent) -> Event {
    Event::default()
        .id(number.to_string())
        .event(event.name())
        .json_data(event)
        .unwrap_or_else(|_| Event::default().event("error").data("{}"))
}

fn live_events(live: Arc<Live>, mut seen: usize) -> impl Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        let mut changes = live.subscribe();
        loop {
            changes.mark_unchanged();
            for event in live.since(seen) {
                seen += 1;
                let last = event.is_last();
                yield Ok(to_sse(seen, &event));
                if last {
                    return;
                }
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    }
}

fn saved_events(saved: Status) -> impl Stream<Item = Result<Event, Infallible>> {
    let end = match saved.status.as_str() {
        "complete" => LiveEvent::Completed {
            finish_reason: "complete",
        },
        "cancelled" => LiveEvent::Cancelled {},
        _ => LiveEvent::Error {
            code: "interrupted",
            message: "The answer stopped early. Please try again.",
            retryable: true,
        },
    };
    let activity = saved.activity.map(|json| json.0).unwrap_or_default();
    let mut events = vec![LiveEvent::Started {
        generation_id: saved.id,
        user_message_id: saved.user_message_id,
        assistant_message_id: saved.assistant_message_id,
    }];
    events.extend(activity.steps.into_iter().map(LiveEvent::Step));
    if !activity.sources.is_empty() {
        events.push(LiveEvent::Sources {
            items: activity.sources,
        });
    }
    events.push(LiveEvent::Snapshot { text: saved.text });
    events.push(end);
    futures_util::stream::iter(
        events
            .into_iter()
            .enumerate()
            .map(|(index, event)| Ok(to_sse(index + 1, &event))),
    )
}
