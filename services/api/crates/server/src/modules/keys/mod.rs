//! Keys that let other apps use the assistant as a person. Only a hash is
//! stored; the key itself is shown once, when it is made.

pub mod openai;

use axum::{
    Json, Router,
    extract::{FromRequestParts, Path, State},
    http::{StatusCode, header, request::Parts},
    routing::{delete, get},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::auth::{extract::CurrentUser, token},
    state::AppState,
    validate::Validator,
};

const KEY_START: &str = "pk_";
/// Enough to tell keys apart, far too little to guess one.
const PREFIX_CHARS: usize = 11;
const MAX_KEYS: i64 = 10;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/keys", get(list_keys).post(create_key))
        .route("/keys/{id}", delete(revoke_key))
}

#[derive(Serialize, ToSchema)]
pub struct ApiKeyInfo {
    pub id: Uuid,
    pub name: String,
    /// The first letters of the key.
    pub prefix: String,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct ApiKeyList {
    items: Vec<ApiKeyInfo>,
}

#[derive(Serialize, ToSchema)]
pub struct NewApiKey {
    #[serde(flatten)]
    info: ApiKeyInfo,
    /// Shown only now. Keep it secret.
    key: String,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateKeyRequest {
    name: String,
}

#[utoipa::path(get, path = "/api/v1/keys", responses((status = 200, body = ApiKeyList)))]
pub async fn list_keys(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<ApiKeyList>, ApiError> {
    let items = sqlx::query_as!(
        ApiKeyInfo,
        "SELECT id, name, prefix, last_used_at, created_at FROM api_keys
         WHERE user_id = $1 AND revoked_at IS NULL ORDER BY created_at DESC",
        user.id
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(ApiKeyList { items }))
}

#[utoipa::path(post, path = "/api/v1/keys", request_body = CreateKeyRequest,
    responses((status = 201, body = NewApiKey), (status = 413, body = ErrorBody),
              (status = 422, body = ErrorBody)))]
pub async fn create_key(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<CreateKeyRequest>,
) -> Result<(StatusCode, Json<NewApiKey>), ApiError> {
    let mut check = Validator::default();
    let name = check.text("name", &body.name, 1, 80);
    check.finish()?;
    let key = format!("{KEY_START}{}", token::Token::generate()?.as_str());
    let prefix: String = key.chars().take(PREFIX_CHARS).collect();
    let mut tx = state.pool.begin().await?;
    // Locks the person's row, so two requests cannot pass the limit together.
    sqlx::query!("SELECT id FROM users WHERE id = $1 FOR UPDATE", user.id)
        .fetch_one(&mut *tx)
        .await?;
    let count = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM api_keys WHERE user_id = $1 AND revoked_at IS NULL"#,
        user.id
    )
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_KEYS {
        return Err(ApiError::TooLarge);
    }
    let info = sqlx::query_as!(
        ApiKeyInfo,
        "INSERT INTO api_keys (user_id, name, prefix, key_hash) VALUES ($1, $2, $3, $4)
         RETURNING id, name, prefix, last_used_at, created_at",
        user.id,
        name,
        prefix,
        token::hash(&key)
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(NewApiKey { info, key })))
}

#[utoipa::path(delete, path = "/api/v1/keys/{id}", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn revoke_key(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let done = sqlx::query!(
        "UPDATE api_keys SET revoked_at = now()
         WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL",
        id,
        user.id
    )
    .execute(&state.pool)
    .await?;
    if done.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A request made with a key, as `Authorization: Bearer pk_...`.
pub struct KeyUser {
    pub id: Uuid,
    pub email_verified: bool,
}

impl FromRequestParts<AppState> for KeyUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let key = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|key| key.starts_with(KEY_START))
            .ok_or(ApiError::Unauthorized)?;
        let found = sqlx::query!(
            r#"UPDATE api_keys k SET last_used_at = now()
               FROM users u
               WHERE k.key_hash = $1 AND k.revoked_at IS NULL AND u.id = k.user_id
                 AND u.deleted_at IS NULL AND u.disabled_at IS NULL
               RETURNING k.user_id, u.email_verified_at IS NOT NULL AS "verified!""#,
            token::hash(key)
        )
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::Unauthorized)?;
        Ok(Self {
            id: found.user_id,
            email_verified: found.verified,
        })
    }
}
