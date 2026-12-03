use axum::{Json, Router, extract::State, routing::get};
use chrono::Utc;

use super::MyUsage;
use crate::{error::ApiError, modules::auth::extract::CurrentUser, state::AppState};

pub fn routes() -> Router<AppState> {
    Router::new().route("/me/usage", get(my_usage))
}

#[utoipa::path(get, path = "/api/v1/me/usage", responses((status = 200, body = MyUsage)))]
pub async fn my_usage(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<MyUsage>, ApiError> {
    Ok(Json(state.usage.mine(user.id, Utc::now()).await?))
}
