use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::service::{self, Conversation, MessageView};
use crate::{
    error::{ApiError, ErrorBody},
    modules::auth::extract::CurrentUser,
    state::AppState,
};

const DEFAULT_LIMIT: i64 = 30;
const MAX_LIMIT: i64 = 100;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/conversations", get(list).post(create))
        .route("/conversations/{id}", get(open))
        .route("/conversations/{id}/messages", get(messages))
}

#[derive(Deserialize, IntoParams)]
pub struct PageQuery {
    /// From `next_cursor`.
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct ConversationList {
    items: Vec<Conversation>,
    next_cursor: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct MessageList {
    items: Vec<MessageView>,
}

fn parse_cursor(text: &str) -> Option<(DateTime<Utc>, Uuid)> {
    let (micros, id) = text.split_once('_')?;
    let time = DateTime::from_timestamp_micros(micros.parse().ok()?)?;
    Some((time, id.parse().ok()?))
}

#[utoipa::path(get, path = "/api/v1/conversations", params(PageQuery),
    responses((status = 200, body = ConversationList), (status = 400, body = ErrorBody)))]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(page): Query<PageQuery>,
) -> Result<Json<ConversationList>, ApiError> {
    let limit = page.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let after = match page.cursor.as_deref() {
        Some(text) => Some(parse_cursor(text).ok_or(ApiError::BadRequest)?),
        None => None,
    };
    // One extra row shows whether there is another page.
    let mut items = service::list(&state.pool, user.id, after, limit + 1).await?;
    let more = items.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    if more {
        items.pop();
    }
    let next_cursor = items
        .last()
        .filter(|_| more)
        .map(|last| format!("{}_{}", last.last_message_at.timestamp_micros(), last.id));
    Ok(Json(ConversationList { items, next_cursor }))
}

#[utoipa::path(post, path = "/api/v1/conversations", responses((status = 201, body = Conversation)))]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<(StatusCode, Json<Conversation>), ApiError> {
    let conversation = service::create(&state.pool, user.id).await?;
    Ok((StatusCode::CREATED, Json(conversation)))
}

#[utoipa::path(get, path = "/api/v1/conversations/{id}", params(("id" = Uuid, Path)),
    responses((status = 200, body = Conversation), (status = 404, body = ErrorBody)))]
pub async fn open(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<Conversation>, ApiError> {
    Ok(Json(service::find(&state.pool, user.id, id).await?))
}

#[utoipa::path(get, path = "/api/v1/conversations/{id}/messages", params(("id" = Uuid, Path)),
    responses((status = 200, body = MessageList), (status = 404, body = ErrorBody)))]
pub async fn messages(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<Json<MessageList>, ApiError> {
    let items = service::messages(&state.pool, user.id, id).await?;
    Ok(Json(MessageList { items }))
}
