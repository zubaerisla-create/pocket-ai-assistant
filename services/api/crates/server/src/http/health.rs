use std::time::Duration;

use axum::{Json, extract::State};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    db,
    error::{ApiError, ErrorBody},
    state::AppState,
};

const DATABASE_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Serialize, ToSchema)]
pub struct Health {
    status: HealthStatus,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum HealthStatus {
    Ok,
}

const OK: Json<Health> = Json(Health {
    status: HealthStatus::Ok,
});

/// The process is running.
#[utoipa::path(get, path = "/health/live", responses((status = 200, body = Health)))]
pub async fn live() -> Json<Health> {
    OK
}

/// The process can reach its database.
#[utoipa::path(
    get,
    path = "/health/ready",
    responses((status = 200, body = Health), (status = 503, body = ErrorBody))
)]
pub async fn ready(State(state): State<AppState>) -> Result<Json<Health>, ApiError> {
    match tokio::time::timeout(DATABASE_CHECK_TIMEOUT, db::ping(&state.pool)).await {
        Ok(Ok(())) => Ok(OK),
        Ok(Err(error)) => {
            tracing::warn!(%error, "database check failed");
            Err(ApiError::Unavailable)
        }
        Err(_) => {
            tracing::warn!("database check timed out");
            Err(ApiError::Unavailable)
        }
    }
}
