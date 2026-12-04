//! For admins: see how the site is used, change each person's limits, and
//! look after what the assistant has learned.

use axum::{
    Json, Router,
    extract::{FromRequestParts, Path, State},
    http::{StatusCode, request::Parts},
    routing::{delete, get, patch},
};
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::{auth::extract::CurrentUser, learning::LearnedAnswer},
    state::AppState,
    validate::Validator,
};

const MOST_REQUESTS: i64 = 100_000;
const MOST_TOKENS: i64 = 1_000_000_000;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/overview", get(overview))
        .route("/admin/users", get(users))
        .route("/admin/users/{id}", patch(update_user))
        .route("/admin/plan", get(plan).put(update_plan))
        .route("/admin/learned", get(learned))
        .route("/admin/learned/{id}", delete(forget_learned))
}

/// A logged-in admin. Others get "not found", so the pages stay hidden.
pub struct Admin {
    pub id: Uuid,
}

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = CurrentUser::from_request_parts(parts, state).await?;
        let is_admin = sqlx::query_scalar!(
            r#"SELECT role = 'admin' AS "admin!" FROM users WHERE id = $1"#,
            user.id
        )
        .fetch_one(&state.pool)
        .await?;
        if !is_admin {
            return Err(ApiError::NotFound);
        }
        Ok(Self { id: user.id })
    }
}

#[derive(Serialize, ToSchema)]
pub struct Overview {
    pub users: i64,
    pub active_today: i64,
    pub requests_today: i64,
    pub tokens_today: i64,
    pub failed_today: i64,
    /// Seconds from question to finished answer, today.
    pub average_answer_seconds: Option<f64>,
    pub learned_answers: i64,
    pub learned_facts: i64,
    pub api_keys: i64,
}

#[utoipa::path(get, path = "/api/v1/admin/overview",
    responses((status = 200, body = Overview), (status = 404, body = ErrorBody)))]
pub async fn overview(State(state): State<AppState>, _: Admin) -> Result<Json<Overview>, ApiError> {
    let today = Utc::now().date_naive();
    let row = sqlx::query_as!(
        Overview,
        r#"SELECT
             (SELECT count(*) FROM users WHERE deleted_at IS NULL) AS "users!",
             (SELECT count(*) FROM spend_periods WHERE scope LIKE 'user:%'
                AND period_kind = 'day' AND period_start = $1 AND request_count > 0)
                AS "active_today!",
             (SELECT COALESCE(sum(request_count), 0)::bigint FROM spend_periods
                WHERE scope LIKE 'user:%' AND period_kind = 'day' AND period_start = $1)
                AS "requests_today!",
             (SELECT COALESCE(sum(used_tokens), 0)::bigint FROM spend_periods
                WHERE scope LIKE 'user:%' AND period_kind = 'day' AND period_start = $1)
                AS "tokens_today!",
             (SELECT count(*) FROM generations WHERE started_at >= $1::date
                AND status IN ('failed', 'interrupted')) AS "failed_today!",
             (SELECT avg(extract(epoch FROM finished_at - started_at))::float8 FROM generations
                WHERE started_at >= $1::date AND status = 'complete')
                AS average_answer_seconds,
             (SELECT count(*) FROM learned_answers) AS "learned_answers!",
             (SELECT count(*) FROM memories) AS "learned_facts!",
             (SELECT count(*) FROM api_keys WHERE revoked_at IS NULL) AS "api_keys!""#,
        today
    )
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

#[derive(Serialize, ToSchema)]
pub struct AdminUser {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    /// "user" or "admin".
    pub role: String,
    pub disabled: bool,
    pub created_at: DateTime<Utc>,
    pub last_active_at: Option<DateTime<Utc>>,
    pub requests_today: i32,
    pub tokens_today: i64,
    pub tokens_this_month: i64,
    /// What applies now: the person's own limit, or the plan's.
    pub request_limit: i32,
    pub token_limit: i64,
    /// Set by an admin. Empty: the plan's limit.
    pub custom_request_limit: Option<i32>,
    pub custom_token_limit: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct AdminUserList {
    items: Vec<AdminUser>,
}

#[utoipa::path(get, path = "/api/v1/admin/users",
    responses((status = 200, body = AdminUserList), (status = 404, body = ErrorBody)))]
pub async fn users(
    State(state): State<AppState>,
    _: Admin,
) -> Result<Json<AdminUserList>, ApiError> {
    let today = Utc::now().date_naive();
    let month = today.with_day0(0).unwrap_or(today);
    let items = sqlx::query_as!(
        AdminUser,
        r#"SELECT u.id, u.email::text AS "email!", u.display_name, u.role,
                  u.disabled_at IS NOT NULL AS "disabled!", u.created_at,
                  (SELECT max(c.last_message_at) FROM conversations c WHERE c.user_id = u.id)
                      AS last_active_at,
                  COALESCE(d.request_count, 0) AS "requests_today!",
                  COALESCE(d.reserved_tokens + d.used_tokens, 0) AS "tokens_today!",
                  COALESCE(m.used_tokens, 0) AS "tokens_this_month!",
                  COALESCE(u.daily_request_limit, p.daily_request_limit) AS "request_limit!",
                  COALESCE(u.daily_token_limit, p.daily_token_limit) AS "token_limit!",
                  u.daily_request_limit AS custom_request_limit,
                  u.daily_token_limit AS custom_token_limit
           FROM users u JOIN plans p ON p.code = u.plan_code
           LEFT JOIN spend_periods d ON d.scope = 'user:' || u.id
                AND d.period_kind = 'day' AND d.period_start = $1
           LEFT JOIN spend_periods m ON m.scope = 'user:' || u.id
                AND m.period_kind = 'month' AND m.period_start = $2
           WHERE u.deleted_at IS NULL
           ORDER BY u.created_at"#,
        today,
        month
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(AdminUserList { items }))
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateUserRequest {
    /// "user" or "admin".
    role: String,
    disabled: bool,
    /// Empty: the plan's limit.
    custom_request_limit: Option<i32>,
    custom_token_limit: Option<i64>,
}

#[utoipa::path(patch, path = "/api/v1/admin/users/{id}", params(("id" = Uuid, Path)),
    request_body = UpdateUserRequest,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update_user(
    State(state): State<AppState>,
    admin: Admin,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<UpdateUserRequest>,
) -> Result<StatusCode, ApiError> {
    let mut check = Validator::default();
    check.require(
        "role",
        body.role == "user" || body.role == "admin",
        "Choose user or admin.",
    );
    check.require(
        "role",
        id != admin.id || (body.role == "admin" && !body.disabled),
        "You cannot remove your own admin role or turn off your own account.",
    );
    check.require(
        "custom_request_limit",
        body.custom_request_limit
            .is_none_or(|n| (0..=MOST_REQUESTS).contains(&i64::from(n))),
        "Use a number from 0 to 100,000.",
    );
    check.require(
        "custom_token_limit",
        body.custom_token_limit
            .is_none_or(|n| (0..=MOST_TOKENS).contains(&n)),
        "Use a number from 0 to 1,000,000,000.",
    );
    check.finish()?;
    let mut tx = state.pool.begin().await?;
    let done = sqlx::query!(
        "UPDATE users SET role = $2, daily_request_limit = $3, daily_token_limit = $4,
                disabled_at = CASE WHEN $5 THEN COALESCE(disabled_at, now()) END,
                updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
        id,
        body.role,
        body.custom_request_limit,
        body.custom_token_limit,
        body.disabled
    )
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    if body.disabled {
        sqlx::query!("DELETE FROM sessions WHERE user_id = $1", id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Limits for everyone without their own.
#[derive(Serialize, Deserialize, ToSchema)]
pub struct PlanLimits {
    pub daily_request_limit: i32,
    pub daily_token_limit: i64,
}

#[utoipa::path(get, path = "/api/v1/admin/plan",
    responses((status = 200, body = PlanLimits), (status = 404, body = ErrorBody)))]
pub async fn plan(State(state): State<AppState>, _: Admin) -> Result<Json<PlanLimits>, ApiError> {
    Ok(Json(
        sqlx::query_as!(
            PlanLimits,
            "SELECT daily_request_limit, daily_token_limit FROM plans WHERE code = 'free'"
        )
        .fetch_one(&state.pool)
        .await?,
    ))
}

#[utoipa::path(put, path = "/api/v1/admin/plan", request_body = PlanLimits,
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn update_plan(
    State(state): State<AppState>,
    _: Admin,
    JsonBody(body): JsonBody<PlanLimits>,
) -> Result<StatusCode, ApiError> {
    let mut check = Validator::default();
    check.require(
        "daily_request_limit",
        (0..=MOST_REQUESTS).contains(&i64::from(body.daily_request_limit)),
        "Use a number from 0 to 100,000.",
    );
    check.require(
        "daily_token_limit",
        (0..=MOST_TOKENS).contains(&body.daily_token_limit),
        "Use a number from 0 to 1,000,000,000.",
    );
    check.finish()?;
    sqlx::query!(
        "UPDATE plans SET daily_request_limit = $1, daily_token_limit = $2 WHERE code = 'free'",
        body.daily_request_limit,
        body.daily_token_limit
    )
    .execute(&state.pool)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, ToSchema)]
pub struct LearnedList {
    items: Vec<LearnedAnswer>,
}

#[utoipa::path(get, path = "/api/v1/admin/learned",
    responses((status = 200, body = LearnedList), (status = 404, body = ErrorBody)))]
pub async fn learned(
    State(state): State<AppState>,
    _: Admin,
) -> Result<Json<LearnedList>, ApiError> {
    Ok(Json(LearnedList {
        items: state.learning.list().await?,
    }))
}

#[utoipa::path(delete, path = "/api/v1/admin/learned/{id}", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn forget_learned(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.learning.forget(id).await?;
    Ok(StatusCode::NO_CONTENT)
}
