//! Which AI models exist, who may use them, and what they cost.

pub mod companies;
pub mod handlers;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use ai::{ChatProvider, Usage};
use chrono::{DateTime, Utc};
use secrecy::SecretString;
use serde::Serialize;
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::ApiError;

pub const FREE_GEMINI_NOTICE: &str =
    "Test only. Google may read and use what you write. Do not share anything personal.";

pub struct Provider {
    pub chat: Arc<dyn ChatProvider>,
    /// A free key: no money is spent, only request limits apply.
    pub free: bool,
    /// Runs without a graphics card: the first word can take minutes.
    pub slow: bool,
    /// Shown to people next to the model.
    pub notice: Option<String>,
}

/// A key (and account) saved on the admin page, with the connection made from it.
type Keyed = HashMap<String, ((String, Option<String>), Arc<dyn ChatProvider>)>;

#[derive(Clone)]
pub struct Catalog {
    pool: PgPool,
    /// Set up from the server's settings at start.
    providers: Arc<HashMap<String, Provider>>,
    /// Made from keys the admin saved, and made again when a key changes.
    keyed: Arc<Mutex<Keyed>>,
}

/// What a model's company gives: from a saved key, or from the settings.
struct Using {
    chat: Arc<dyn ChatProvider>,
    free: bool,
    slow: bool,
    notice: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ModelInfo {
    pub id: Uuid,
    pub name: String,
    pub provider: String,
    /// A warning to show, if any.
    pub notice: Option<String>,
}

pub struct Route {
    pub model_id: Uuid,
    pub provider_code: String,
    pub remote_id: String,
    pub context_tokens: i32,
    pub max_output_tokens: i32,
    pub chat: Arc<dyn ChatProvider>,
    pub slow: bool,
    pub price: Price,
}

#[derive(Clone, Copy)]
pub struct Price {
    pub input: i64,
    pub cached: i64,
    pub output: i64,
}

impl Price {
    /// Rounded up, so many tiny calls are never free.
    #[must_use]
    pub fn cost(&self, usage: &Usage) -> i64 {
        let part = |tokens: u64, price: i64| i128::from(tokens) * i128::from(price);
        let cached = usage.cached_tokens.min(usage.input_tokens);
        let total = part(usage.input_tokens - cached, self.input)
            + part(cached, self.cached)
            + part(usage.output_tokens + usage.reasoning_tokens, self.output);
        i64::try_from((total + 999_999) / 1_000_000).unwrap_or(i64::MAX)
    }
}

impl Catalog {
    #[must_use]
    pub fn new(pool: PgPool, providers: HashMap<String, Provider>) -> Self {
        Self {
            pool,
            providers: Arc::new(providers),
            keyed: Arc::default(),
        }
    }

    /// A key saved on the admin page wins over the server's settings.
    fn using(&self, code: &str, key: Option<&str>, account: Option<&str>) -> Option<Using> {
        if let Some(key) = key
            && let Some(chat) = self.keyed_chat(code, key, account)
        {
            let gemini = code == "gemini";
            return Some(Using {
                chat,
                // Gemini keys from AI Studio are free; the others are paid by the admin.
                free: gemini,
                slow: false,
                notice: gemini.then(|| FREE_GEMINI_NOTICE.to_owned()),
            });
        }
        let provider = self.providers.get(code)?;
        Some(Using {
            chat: provider.chat.clone(),
            free: provider.free,
            slow: provider.slow,
            notice: provider.notice.clone(),
        })
    }

    fn keyed_chat(
        &self,
        code: &str,
        key: &str,
        account: Option<&str>,
    ) -> Option<Arc<dyn ChatProvider>> {
        let mut keyed = self
            .keyed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let wanted = (key.to_owned(), account.map(str::to_owned));
        if let Some((saved, chat)) = keyed.get(code)
            && *saved == wanted
        {
            return Some(chat.clone());
        }
        match companies::connect(code, &SecretString::from(key.to_owned()), account)? {
            Ok(connection) => {
                keyed.insert(code.to_owned(), (wanted, connection.chat.clone()));
                Some(connection.chat)
            }
            Err(error) => {
                tracing::warn!(code, %error, "a saved AI key could not be used");
                None
            }
        }
    }

    /// True when the company has a key or was set up by the server's settings.
    #[must_use]
    pub fn ready(&self, code: &str, key: Option<&str>, account: Option<&str>) -> bool {
        self.using(code, key, account).is_some()
    }

    pub async fn available(&self, user_id: Uuid) -> Result<Vec<ModelInfo>, ApiError> {
        let rows = sqlx::query!(
            r#"SELECT m.id, m.name, p.code, p.name AS provider, p.api_key, p.account_id
               FROM ai_models m
               JOIN ai_providers p ON p.code = m.provider_code
               JOIN plan_models pm ON pm.model_id = m.id
               JOIN users u ON u.plan_code = pm.plan_code
               WHERE u.id = $1 AND m.enabled AND p.enabled
                 AND (SELECT enabled FROM ai_switch)
               ORDER BY p.sort_order, m.sort_order, m.name"#,
            user_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let using =
                    self.using(&row.code, row.api_key.as_deref(), row.account_id.as_deref())?;
                Some(ModelInfo {
                    id: row.id,
                    name: row.name,
                    provider: row.provider,
                    notice: using.notice,
                })
            })
            .collect())
    }

    pub async fn available_for_plan(&self, plan_code: &str) -> Result<Vec<ModelInfo>, ApiError> {
        let rows = sqlx::query!(
            r#"SELECT m.id, m.name, p.code, p.name AS provider, p.api_key, p.account_id
               FROM ai_models m
               JOIN ai_providers p ON p.code = m.provider_code
               JOIN plan_models pm ON pm.model_id = m.id
               WHERE pm.plan_code = $1 AND m.enabled AND p.enabled
                 AND (SELECT enabled FROM ai_switch)
               ORDER BY p.sort_order, m.sort_order, m.name"#,
            plan_code
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let using =
                    self.using(&row.code, row.api_key.as_deref(), row.account_id.as_deref())?;
                Some(ModelInfo {
                    id: row.id,
                    name: row.name,
                    provider: row.provider,
                    notice: using.notice,
                })
            })
            .collect())
    }

    pub async fn is_on(&self) -> Result<bool, ApiError> {
        let on = sqlx::query_scalar!("SELECT enabled FROM ai_switch")
            .fetch_optional(&self.pool)
            .await?;
        Ok(on == Some(true))
    }

    /// The next model to try when one could not answer (out of tokens, busy or
    /// broken), in the order the chat lists them, with its name.
    pub async fn fallback(
        &self,
        user_id: Uuid,
        tried: &[Uuid],
        now: DateTime<Utc>,
    ) -> Option<(Route, String)> {
        let models = self.available(user_id).await.ok()?;
        for model in models
            .into_iter()
            .filter(|model| !tried.contains(&model.id))
        {
            if let Ok(route) = self.route(user_id, model.id, now).await {
                return Some((route, model.name));
            }
        }
        None
    }

    pub async fn fallback_for_plan(
        &self,
        plan_code: &str,
        tried: &[Uuid],
        now: DateTime<Utc>,
    ) -> Option<(Route, String)> {
        let models = self.available_for_plan(plan_code).await.ok()?;
        for model in models
            .into_iter()
            .filter(|model| !tried.contains(&model.id))
        {
            if let Ok(route) = self.route_for_plan(plan_code, model.id, now).await {
                return Some((route, model.name));
            }
        }
        None
    }

    /// Checks everything again, because model IDs from clients are not trusted.
    pub async fn route(
        &self,
        user_id: Uuid,
        model_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Route, ApiError> {
        if !self.is_on().await? {
            return Err(ApiError::AiOff);
        }
        let row = sqlx::query!(
            r#"SELECT m.remote_id, m.provider_code, m.context_tokens, m.max_output_tokens, p.api_key,
                      p.account_id,
                      price.input_micros_per_million AS input,
                      price.cached_micros_per_million AS cached,
                      price.output_micros_per_million AS output
               FROM ai_models m
               JOIN ai_providers p ON p.code = m.provider_code
               JOIN plan_models pm ON pm.model_id = m.id
               JOIN users u ON u.plan_code = pm.plan_code
               JOIN LATERAL (SELECT * FROM model_prices
                             WHERE model_id = m.id AND effective_from <= $3
                             ORDER BY effective_from DESC LIMIT 1) price ON true
               WHERE m.id = $1 AND u.id = $2 AND m.enabled AND p.enabled"#,
            model_id,
            user_id,
            now
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(ApiError::ModelNotAvailable)?;
        let provider = self
            .using(
                &row.provider_code,
                row.api_key.as_deref(),
                row.account_id.as_deref(),
            )
            .ok_or(ApiError::ModelNotAvailable)?;
        Ok(Route {
            model_id,
            chat: provider.chat,
            slow: provider.slow,
            provider_code: row.provider_code,
            remote_id: row.remote_id,
            context_tokens: row.context_tokens,
            max_output_tokens: row.max_output_tokens,
            price: if provider.free {
                Price {
                    input: 0,
                    cached: 0,
                    output: 0,
                }
            } else {
                Price {
                    input: row.input,
                    cached: row.cached,
                    output: row.output,
                }
            },
        })
    }

    pub async fn route_for_plan(
        &self,
        plan_code: &str,
        model_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Route, ApiError> {
        if !self.is_on().await? {
            return Err(ApiError::AiOff);
        }
        let row = sqlx::query!(
            r#"SELECT m.remote_id, m.provider_code, m.context_tokens, m.max_output_tokens, p.api_key,
                      p.account_id,
                      price.input_micros_per_million AS input,
                      price.cached_micros_per_million AS cached,
                      price.output_micros_per_million AS output
               FROM ai_models m
               JOIN ai_providers p ON p.code = m.provider_code
               JOIN plan_models pm ON pm.model_id = m.id
               JOIN LATERAL (SELECT * FROM model_prices
                             WHERE model_id = m.id AND effective_from <= $3
                             ORDER BY effective_from DESC LIMIT 1) price ON true
               WHERE m.id = $1 AND pm.plan_code = $2 AND m.enabled AND p.enabled"#,
            model_id,
            plan_code,
            now
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(ApiError::ModelNotAvailable)?;
        let provider = self
            .using(
                &row.provider_code,
                row.api_key.as_deref(),
                row.account_id.as_deref(),
            )
            .ok_or(ApiError::ModelNotAvailable)?;
        Ok(Route {
            model_id,
            chat: provider.chat,
            slow: provider.slow,
            provider_code: row.provider_code,
            remote_id: row.remote_id,
            context_tokens: row.context_tokens,
            max_output_tokens: row.max_output_tokens,
            price: if provider.free {
                Price {
                    input: 0,
                    cached: 0,
                    output: 0,
                }
            } else {
                Price {
                    input: row.input,
                    cached: row.cached,
                    output: row.output,
                }
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_counts_every_kind_of_token() {
        let price = Price {
            input: 300_000,
            cached: 30_000,
            output: 2_500_000,
        };
        let usage = Usage {
            input_tokens: 1_000_000,
            cached_tokens: 500_000,
            output_tokens: 600_000,
            reasoning_tokens: 400_000,
        };
        assert_eq!(price.cost(&usage), 150_000 + 15_000 + 2_500_000);
        let tiny = Usage {
            input_tokens: 1,
            ..Usage::default()
        };
        assert_eq!(price.cost(&tiny), 1);
        assert_eq!(price.cost(&Usage::default()), 0);
    }
}
