use axum::{Json, Router, extract::State, routing::get};
use serde::Serialize;
use utoipa::ToSchema;

use super::ModelInfo;
use crate::{error::ApiError, modules::auth::extract::CurrentUser, state::AppState};

pub fn routes() -> Router<AppState> {
    Router::new().route("/models", get(models))
}

#[derive(Serialize, ToSchema)]
pub struct ModelList {
    items: Vec<ModelInfo>,
}

#[utoipa::path(get, path = "/api/v1/models", responses((status = 200, body = ModelList)))]
pub async fn models(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<ModelList>, ApiError> {
    let items = state.catalog.available(user.id).await?;
    Ok(Json(ModelList { items }))
}
