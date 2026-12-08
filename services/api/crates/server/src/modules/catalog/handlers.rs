use axum::{Json, Router, extract::State, routing::get};
use serde::Serialize;
use utoipa::ToSchema;

use super::ModelInfo;
use crate::{error::ApiError, modules::auth::extract::OptionalUser, state::AppState};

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
    OptionalUser(user): OptionalUser,
) -> Result<Json<ModelList>, ApiError> {
    let items = match user {
        Some(user) => state.catalog.available(user.id).await?,
        None => state.catalog.available_for_plan("free").await?,
    };
    Ok(Json(ModelList { items }))
}
