use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, HeaderName, StatusCode},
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
    service::{MAX_MESSAGE_CHARS, Send, Status},
};
use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::auth::{extract::CurrentUser, limiter::Rule},
    state::AppState,
    validate::Validator,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/conversations/{id}/messages", post(send))
        .route("/generations/{id}", get(status))
        .route("/generations/{id}/events", get(events))
        .route("/generations/{id}/cancel", post(cancel))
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
