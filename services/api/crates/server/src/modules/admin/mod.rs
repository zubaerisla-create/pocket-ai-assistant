//! For the admin: see how the site is used, run each person's account, open or
//! close sign-ups, and look after what the assistant has learned.
//!
//! Only the person with `ADMIN_EMAIL`, once confirmed, is the admin.

use axum::{
    Json, Router,
    extract::{FromRequestParts, Path, State},
    http::{StatusCode, request::Parts},
    routing::{delete, get, patch, post},
};
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::{auth::extract::CurrentUser, learning::LearnedAnswer, users},
    state::AppState,
    validate::Validator,
};

pub mod models;

const MOST_REQUESTS: i64 = 100_000;
const MOST_TOKENS: i64 = 1_000_000_000;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/overview", get(overview))
        .route("/admin/users", get(users))
        .route("/admin/users/{id}", patch(update_user).delete(delete_user))
        .route("/admin/users/{id}/logout", post(log_out_user))
        .route("/admin/users/{id}/verify", post(verify_user))
        .route("/admin/users/{id}/reset-usage", post(reset_usage))
        .route("/admin/site", get(site).put(update_site))
        .route("/admin/plan", get(plan).put(update_plan))
        .route("/admin/learned", get(learned))
        .route("/admin/learned/{id}", delete(forget_learned))
        .merge(models::routes())
}

/// The logged-in admin. Others get "not found", so the pages stay hidden.
pub struct Admin {
    pub id: Uuid,
}

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = CurrentUser::from_request_parts(parts, state).await?;
        let me = users::repo::find(&state.pool, user.id, &state.settings.admin_email).await?;
        if !me.is_some_and(|me| me.is_admin) {
            return Err(ApiError::NotFound);
        }
        Ok(Self { id: user.id })
    }
}

/// Whether new people may create accounts. Open unless the admin closed it.
pub async fn signups_open(pool: &sqlx::PgPool) -> sqlx::Result<bool> {
    Ok(
        sqlx::query_scalar!("SELECT signups_open FROM site_settings")
            .fetch_optional(pool)
            .await?
            .unwrap_or(true),
    )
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
    pub is_admin: bool,
    pub email_verified: bool,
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
        r#"SELECT u.id, u.email::text AS "email!", u.display_name,
                  (u.email = $3::text::citext AND u.email_verified_at IS NOT NULL) AS "is_admin!",
                  u.email_verified_at IS NOT NULL AS "email_verified!",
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
        month,
        state.settings.admin_email
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(AdminUserList { items }))
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateUserRequest {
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
        "disabled",
        id != admin.id || !body.disabled,
        "You cannot turn off your own account.",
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
        "UPDATE users SET daily_request_limit = $2, daily_token_limit = $3,
                disabled_at = CASE WHEN $4 THEN COALESCE(disabled_at, now()) END,
                updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
        id,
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

/// Ends every login of one person.
#[utoipa::path(post, path = "/api/v1/admin/users/{id}/logout", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn log_out_user(
    State(state): State<AppState>,
    admin: Admin,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut check = Validator::default();
    check.require("id", id != admin.id, "Use Settings to log yourself out.");
    check.finish()?;
    sqlx::query!("DELETE FROM sessions WHERE user_id = $1", id)
        .execute(&state.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Confirms an email for someone whose link did not arrive.
#[utoipa::path(post, path = "/api/v1/admin/users/{id}/verify", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn verify_user(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let done = sqlx::query!(
        "UPDATE users SET email_verified_at = COALESCE(email_verified_at, now()), updated_at = now()
         WHERE id = $1 AND deleted_at IS NULL",
        id
    )
    .execute(&state.pool)
    .await?;
    if done.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Gives back today's questions and tokens. Answers still running keep theirs.
#[utoipa::path(post, path = "/api/v1/admin/users/{id}/reset-usage", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn reset_usage(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    sqlx::query!(
        "UPDATE spend_periods SET request_count = 0, used_tokens = 0
         WHERE scope = 'user:' || $1::uuid AND period_kind = 'day' AND period_start = $2",
        id,
        Utc::now().date_naive()
    )
    .execute(&state.pool)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Deletes an account and everything in it. Cannot be undone.
#[utoipa::path(delete, path = "/api/v1/admin/users/{id}", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn delete_user(
    State(state): State<AppState>,
    admin: Admin,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut check = Validator::default();
    check.require(
        "id",
        id != admin.id,
        "You cannot delete your own account here.",
    );
    check.finish()?;
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM users WHERE id = $1 AND deleted_at IS NULL) AS "exists!""#,
        id
    )
    .fetch_one(&state.pool)
    .await?;
    if !exists {
        return Err(ApiError::NotFound);
    }
    users::repo::delete(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Choices for the whole site.
#[derive(Serialize, Deserialize, ToSchema)]
pub struct SiteSettings {
    /// Whether new people may create accounts.
    pub signups_open: bool,
}

#[utoipa::path(get, path = "/api/v1/admin/site",
    responses((status = 200, body = SiteSettings), (status = 404, body = ErrorBody)))]
pub async fn site(State(state): State<AppState>, _: Admin) -> Result<Json<SiteSettings>, ApiError> {
    Ok(Json(SiteSettings {
        signups_open: signups_open(&state.pool).await?,
    }))
}

#[utoipa::path(put, path = "/api/v1/admin/site", request_body = SiteSettings,
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update_site(
    State(state): State<AppState>,
    _: Admin,
    JsonBody(body): JsonBody<SiteSettings>,
) -> Result<StatusCode, ApiError> {
    sqlx::query!(
        "INSERT INTO site_settings (id, signups_open) VALUES (true, $1)
         ON CONFLICT (id) DO UPDATE SET signups_open = $1, updated_at = now()",
        body.signups_open
    )
    .execute(&state.pool)
    .await?;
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
