use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    routing::post,
};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::auth::extract::CurrentUser,
    state::AppState,
    validate::Validator,
};

pub fn routes() -> Router<AppState> {
    Router::new().route("/messages/{id}/rating", post(rate))
}

#[derive(Deserialize, ToSchema)]
pub struct RateRequest {
    /// 1 good, -1 bad, 0 removes the rating.
    rating: i16,
}

/// Bad answers are not given again to anyone.
#[utoipa::path(post, path = "/api/v1/messages/{id}/rating", params(("id" = Uuid, Path)),
    request_body = RateRequest,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn rate(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<RateRequest>,
) -> Result<StatusCode, ApiError> {
    let mut check = Validator::default();
    check.require("rating", (-1..=1).contains(&body.rating), "Use 1, -1 or 0.");
    check.finish()?;
    state.learning.rate(user.id, id, body.rating).await?;
    Ok(StatusCode::NO_CONTENT)
}
