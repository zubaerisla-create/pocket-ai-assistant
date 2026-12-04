use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::service::{DocumentInfo, MAX_DOCUMENT_CHARS, MAX_MEMORY_CHARS, Memory};
use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::auth::extract::CurrentUser,
    state::AppState,
    validate::Validator,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/memories", get(memories).post(remember))
        .route("/memories/{id}", delete(forget))
        .route("/documents", get(documents).post(add_document))
        .route("/documents/{id}", delete(remove_document))
}

#[derive(Serialize, ToSchema)]
pub struct MemoryList {
    items: Vec<Memory>,
}

#[derive(Serialize, ToSchema)]
pub struct DocumentList {
    items: Vec<DocumentInfo>,
}

#[derive(Deserialize, ToSchema)]
pub struct RememberRequest {
    text: String,
}

#[derive(Deserialize, ToSchema)]
pub struct DocumentRequest {
    title: String,
    /// Plain text. Read files in the browser first.
    text: String,
}

#[utoipa::path(get, path = "/api/v1/memories", responses((status = 200, body = MemoryList)))]
pub async fn memories(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<MemoryList>, ApiError> {
    let items = state.knowledge.memories(user.id).await?;
    Ok(Json(MemoryList { items }))
}

#[utoipa::path(post, path = "/api/v1/memories", request_body = RememberRequest,
    responses((status = 201, body = Memory), (status = 413, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn remember(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<RememberRequest>,
) -> Result<(StatusCode, Json<Memory>), ApiError> {
    let mut check = Validator::default();
    let text = check.text("text", &body.text, 1, MAX_MEMORY_CHARS);
    check.finish()?;
    let memory = state.knowledge.remember(user.id, &text).await?;
    Ok((StatusCode::CREATED, Json(memory)))
}

#[utoipa::path(delete, path = "/api/v1/memories/{id}", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn forget(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.knowledge.forget(user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/v1/documents", responses((status = 200, body = DocumentList)))]
pub async fn documents(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<DocumentList>, ApiError> {
    let items = state.knowledge.documents(user.id).await?;
    Ok(Json(DocumentList { items }))
}

#[utoipa::path(post, path = "/api/v1/documents", request_body = DocumentRequest,
    responses((status = 201, body = DocumentInfo), (status = 413, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn add_document(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<DocumentRequest>,
) -> Result<(StatusCode, Json<DocumentInfo>), ApiError> {
    let mut check = Validator::default();
    let title = check.text("title", &body.title, 1, 200);
    let text = body.text.replace('\0', "").replace("\r\n", "\n");
    let length = text.trim().chars().count();
    check.require(
        "text",
        (1..=MAX_DOCUMENT_CHARS).contains(&length),
        &format!("Use a file with 1 to {MAX_DOCUMENT_CHARS} letters."),
    );
    check.finish()?;
    let info = state.knowledge.add_document(user.id, &title, &text).await?;
    Ok((StatusCode::CREATED, Json(info)))
}

#[utoipa::path(delete, path = "/api/v1/documents/{id}", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove_document(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.knowledge.remove_document(user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
