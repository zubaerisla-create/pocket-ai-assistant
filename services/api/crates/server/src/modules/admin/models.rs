//! For the admin: give AI companies their keys, and choose which of their
//! models people can pick in the chat.

use std::collections::{BTreeMap, HashSet};

use ai::ProviderError;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, patch, post, put},
};
use chrono::{DateTime, Utc};
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::Admin;
use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::catalog::companies,
    state::AppState,
    validate::Validator,
};

/// For models added by hand; most chat models today take at least this much.
const ADDED_CONTEXT_TOKENS: i32 = 128_000;
const ADDED_MAX_OUTPUT_TOKENS: i32 = 8192;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/providers", get(providers))
        .route("/admin/providers/{code}/key", put(save_key))
        .route("/admin/providers/{code}/offered", get(offered))
        .route("/admin/providers/{code}/models", post(add_model))
        .route("/admin/models/{id}", patch(update_model))
}

#[derive(Serialize, ToSchema)]
pub struct AdminModel {
    pub id: Uuid,
    /// The company's name for it, such as "gpt-5".
    pub remote_id: String,
    pub name: String,
    /// Shown in the chat's model list once the company is ready.
    pub shown: bool,
}

#[derive(Serialize, ToSchema)]
pub struct AdminProvider {
    pub code: String,
    pub name: String,
    /// True when the admin gives this company a key here.
    pub takes_key: bool,
    /// Where the admin can make a key.
    pub key_page: Option<String>,
    /// The start and end of the saved key; the key itself is never sent.
    pub key_hint: Option<String>,
    pub key_updated_at: Option<DateTime<Utc>>,
    /// True when its shown models are in the chat now.
    pub ready: bool,
    /// True when the key needs an account ID too, as at Cloudflare.
    pub needs_account: bool,
    pub account_id: Option<String>,
    pub models: Vec<AdminModel>,
}

#[derive(Serialize, ToSchema)]
pub struct AdminProviderList {
    items: Vec<AdminProvider>,
}

#[utoipa::path(get, path = "/api/v1/admin/providers",
    responses((status = 200, body = AdminProviderList), (status = 404, body = ErrorBody)))]
pub async fn providers(
    State(state): State<AppState>,
    _: Admin,
) -> Result<Json<AdminProviderList>, ApiError> {
    let providers = sqlx::query!(
        "SELECT code, name, api_key, account_id, key_updated_at FROM ai_providers
         WHERE code <> 'fake' ORDER BY sort_order, name"
    )
    .fetch_all(&state.pool)
    .await?;
    let models = sqlx::query!(
        "SELECT id, provider_code, remote_id, name, enabled FROM ai_models
         ORDER BY sort_order, name"
    )
    .fetch_all(&state.pool)
    .await?;
    let items = providers
        .into_iter()
        .map(|provider| AdminProvider {
            takes_key: companies::takes_key(&provider.code),
            key_page: companies::key_page(&provider.code).map(str::to_owned),
            key_hint: provider.api_key.as_deref().map(companies::hint),
            key_updated_at: provider.key_updated_at,
            ready: state.catalog.ready(
                &provider.code,
                provider.api_key.as_deref(),
                provider.account_id.as_deref(),
            ),
            needs_account: companies::needs_account(&provider.code),
            models: models
                .iter()
                .filter(|model| model.provider_code == provider.code)
                .map(|model| AdminModel {
                    id: model.id,
                    remote_id: model.remote_id.clone(),
                    name: model.name.clone(),
                    shown: model.enabled,
                })
                .collect(),
            account_id: provider.account_id,
            code: provider.code,
            name: provider.name,
        })
        .collect();
    Ok(Json(AdminProviderList { items }))
}

#[derive(Deserialize, ToSchema)]
pub struct SaveKeyRequest {
    /// Empty or missing removes the key.
    pub api_key: Option<String>,
    /// Only for companies that ask for one, such as Cloudflare.
    pub account_id: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct SavedKey {
    /// Models hidden from the chat because the key cannot use them.
    pub hidden: Vec<String>,
}

fn invalid(field: &str, message: &str) -> ApiError {
    ApiError::Invalid(BTreeMap::from([(field.to_owned(), message.to_owned())]))
}

struct Saved {
    key: Option<String>,
    account: Option<String>,
}

async fn company(state: &AppState, code: &str) -> Result<Saved, ApiError> {
    if !companies::takes_key(code) {
        return Err(ApiError::NotFound);
    }
    let row = sqlx::query!(
        "SELECT api_key, account_id FROM ai_providers WHERE code = $1",
        code
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Saved {
        key: row.api_key,
        account: row.account_id,
    })
}

fn trimmed(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// The key is tried first: a key the company refuses is not saved. Models the
/// key cannot use are then hidden from the chat.
#[utoipa::path(put, path = "/api/v1/admin/providers/{code}/key", request_body = SaveKeyRequest,
    params(("code" = String, Path)),
    responses((status = 200, body = SavedKey), (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody)))]
pub async fn save_key(
    State(state): State<AppState>,
    _: Admin,
    Path(code): Path<String>,
    JsonBody(body): JsonBody<SaveKeyRequest>,
) -> Result<Json<SavedKey>, ApiError> {
    company(&state, &code).await?;
    let key = trimmed(body.api_key);
    let account = trimmed(body.account_id).filter(|_| companies::needs_account(&code));
    let mut offered = None;
    if let Some(key) = &key {
        let mut check = Validator::default();
        check.require(
            "api_key",
            (8..=500).contains(&key.chars().count()) && !key.chars().any(char::is_whitespace),
            "This does not look like a key. Copy it again, without spaces.",
        );
        if companies::needs_account(&code) {
            check.require(
                "account_id",
                account.as_ref().is_some_and(|account| {
                    (8..=64).contains(&account.len())
                        && account.chars().all(|c| c.is_ascii_alphanumeric())
                }),
                "Copy the account ID from the Cloudflare dashboard (letters and numbers).",
            );
        }
        check.finish()?;
        let connection =
            companies::connect(&code, &SecretString::from(key.clone()), account.as_deref())
                .ok_or(ApiError::NotFound)?
                .map_err(|_| invalid("api_key", "This key has letters a key cannot have."))?;
        match connection.lister.models().await {
            Ok(models) => offered = Some(models),
            Err(ProviderError::Auth) => {
                return Err(invalid(
                    "api_key",
                    "The company did not accept this key. Check it and that the account has credit.",
                ));
            }
            // Some companies do not list models; the key is tried at the first answer.
            Err(_) => {}
        }
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query!(
        "UPDATE ai_providers SET api_key = $2, account_id = $3, key_updated_at = now()
         WHERE code = $1",
        code,
        key,
        account
    )
    .execute(&mut *tx)
    .await?;
    let hidden = match offered {
        Some(models) if !models.is_empty() => {
            let ids: Vec<String> = models.into_iter().map(|model| model.id).collect();
            sqlx::query_scalar!(
                "UPDATE ai_models SET enabled = false
                 WHERE provider_code = $1 AND enabled AND NOT (remote_id = ANY($2))
                 RETURNING name",
                code,
                &ids
            )
            .fetch_all(&mut *tx)
            .await?
        }
        _ => Vec::new(),
    };
    tx.commit().await?;
    Ok(Json(SavedKey { hidden }))
}

#[derive(Serialize, ToSchema)]
pub struct OfferedModel {
    pub id: String,
    pub name: String,
    /// Already in the list on the admin page.
    pub added: bool,
}

#[derive(Serialize, ToSchema)]
pub struct OfferedList {
    items: Vec<OfferedModel>,
}

/// Every chat model the saved key may use, as the company lists them now.
#[utoipa::path(get, path = "/api/v1/admin/providers/{code}/offered",
    params(("code" = String, Path)),
    responses((status = 200, body = OfferedList), (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody)))]
pub async fn offered(
    State(state): State<AppState>,
    _: Admin,
    Path(code): Path<String>,
) -> Result<Json<OfferedList>, ApiError> {
    let saved = company(&state, &code).await?;
    let key = saved
        .key
        .ok_or_else(|| invalid("api_key", "Save a key first."))?;
    let connection = companies::connect(&code, &SecretString::from(key), saved.account.as_deref())
        .ok_or(ApiError::NotFound)?
        .map_err(|_| invalid("api_key", "The saved key cannot be used. Save it again."))?;
    let offered = connection
        .lister
        .models()
        .await
        .map_err(|error| match error {
            ProviderError::Auth => {
                invalid("api_key", "The company no longer accepts the saved key.")
            }
            _ => ApiError::Unavailable,
        })?;
    let added: HashSet<String> = sqlx::query_scalar!(
        "SELECT remote_id FROM ai_models WHERE provider_code = $1",
        code
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .collect();
    let items = offered
        .into_iter()
        .map(|model| OfferedModel {
            added: added.contains(&model.id),
            id: model.id,
            name: model.name,
        })
        .collect();
    Ok(Json(OfferedList { items }))
}

#[derive(Deserialize, ToSchema)]
pub struct AddModelRequest {
    /// The company's name for it, such as "gpt-5".
    pub remote_id: String,
    /// What people see in the chat.
    pub name: String,
}

/// Adds a model, shown in the chat. Adding one that is there shows it again.
#[utoipa::path(post, path = "/api/v1/admin/providers/{code}/models", request_body = AddModelRequest,
    params(("code" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody), (status = 422, body = ErrorBody)))]
pub async fn add_model(
    State(state): State<AppState>,
    _: Admin,
    Path(code): Path<String>,
    JsonBody(body): JsonBody<AddModelRequest>,
) -> Result<StatusCode, ApiError> {
    company(&state, &code).await?;
    let remote_id = body.remote_id.trim();
    let name = body.name.trim();
    let mut check = Validator::default();
    check.require(
        "remote_id",
        (1..=200).contains(&remote_id.chars().count())
            && !remote_id.chars().any(char::is_whitespace),
        "Write the model's ID as the company writes it, such as gpt-5.",
    );
    check.require(
        "name",
        (1..=80).contains(&name.chars().count()),
        "Write a name of 1 to 80 letters.",
    );
    check.finish()?;
    let mut tx = state.pool.begin().await?;
    let id = sqlx::query_scalar!(
        "INSERT INTO ai_models
             (provider_code, remote_id, name, sort_order, context_tokens, max_output_tokens)
         VALUES ($1, $2, $3,
                 (SELECT COALESCE(max(sort_order), 0) + 1 FROM ai_models WHERE provider_code = $1),
                 $4, $5)
         ON CONFLICT (provider_code, remote_id) DO UPDATE SET name = $3, enabled = true
         RETURNING id",
        code,
        remote_id,
        name,
        ADDED_CONTEXT_TOKENS,
        ADDED_MAX_OUTPUT_TOKENS
    )
    .fetch_one(&mut *tx)
    .await?;
    // The admin pays the company; people are held back by their limits.
    sqlx::query!(
        "INSERT INTO model_prices VALUES ($1, '2026-01-01 00:00+00', 0, 0, 0)
         ON CONFLICT DO NOTHING",
        id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO plan_models SELECT code, $1 FROM plans ON CONFLICT DO NOTHING",
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateModelRequest {
    /// Shown in the chat's model list.
    pub shown: bool,
}

#[utoipa::path(patch, path = "/api/v1/admin/models/{id}", request_body = UpdateModelRequest,
    params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update_model(
    State(state): State<AppState>,
    _: Admin,
    Path(id): Path<Uuid>,
    JsonBody(body): JsonBody<UpdateModelRequest>,
) -> Result<StatusCode, ApiError> {
    let updated = sqlx::query!(
        "UPDATE ai_models SET enabled = $2 WHERE id = $1 AND provider_code <> 'fake'",
        id,
        body.shown
    )
    .execute(&state.pool)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
