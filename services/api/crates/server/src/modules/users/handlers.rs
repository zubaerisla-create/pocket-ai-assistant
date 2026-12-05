use axum::{
    Json, Router,
    extract::State,
    http::{HeaderName, StatusCode},
    routing::get,
};
use serde::Deserialize;
use utoipa::ToSchema;

use super::repo;
pub use super::repo::Me;
use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::auth::{extract::CurrentUser, handlers::cleared},
    state::AppState,
    validate::Validator,
};

pub fn routes() -> Router<AppState> {
    Router::new().route("/me", get(me).patch(update).delete(remove))
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateMeRequest {
    display_name: String,
}

#[derive(Deserialize, ToSchema)]
pub struct DeleteMeRequest {
    password: String,
}

#[utoipa::path(get, path = "/api/v1/me",
    responses((status = 200, body = Me), (status = 401, body = ErrorBody)))]
pub async fn me(State(state): State<AppState>, user: CurrentUser) -> Result<Json<Me>, ApiError> {
    let me = repo::find(&state.pool, user.id, &state.settings.admin_email).await?;
    me.map(Json).ok_or(ApiError::NotFound)
}

#[utoipa::path(patch, path = "/api/v1/me", request_body = UpdateMeRequest,
    responses((status = 204), (status = 422, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<UpdateMeRequest>,
) -> Result<StatusCode, ApiError> {
    let mut check = Validator::default();
    let name = check.text("display_name", &body.display_name, 1, 80);
    check.finish()?;
    repo::rename(&state.pool, user.id, &name).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/v1/me", request_body = DeleteMeRequest,
    responses((status = 204), (status = 401, body = ErrorBody)))]
pub async fn remove(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<DeleteMeRequest>,
) -> Result<(StatusCode, [(HeaderName, String); 1]), ApiError> {
    state.auth.confirm_password(user.id, body.password).await?;
    repo::delete(&state.pool, user.id).await?;
    Ok(cleared(&state))
}
