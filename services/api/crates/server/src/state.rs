use std::{collections::HashMap, sync::Arc, time::Duration};

use ai::{fake::Fake, gemini::Gemini};
use sqlx::PgPool;

use crate::{
    config::{AiConfig, WebSettings},
    error::ApiError,
    mail::Mailer,
    modules::{
        auth::{limiter::Limiter, service::AuthService},
        catalog::{Catalog, Provider},
        generation::service::GenerationService,
        news::News,
        usage::UsageService,
    },
};

const FREE_TIER_NOTICE: &str =
    "Test only. Google may read and use what you write. Do not share anything personal.";

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub auth: AuthService,
    pub catalog: Catalog,
    pub usage: UsageService,
    pub generation: GenerationService,
    pub limiter: Limiter,
    pub settings: Arc<WebSettings>,
}

impl AppState {
    pub fn new(
        pool: PgPool,
        settings: WebSettings,
        mailer: Mailer,
        ai: &AiConfig,
        brand: &str,
    ) -> Result<Self, ApiError> {
        let catalog = Catalog::new(pool.clone(), providers(ai)?);
        let usage = UsageService::new(pool.clone(), ai.budget);
        let generation = GenerationService::new(
            pool.clone(),
            catalog.clone(),
            usage.clone(),
            News::new(),
            brand,
            crate::modules::generation::service::default_times(),
        );
        let limiter = Limiter::default();
        Ok(Self {
            auth: AuthService::new(pool.clone(), mailer, limiter.clone())?,
            catalog,
            usage,
            generation,
            limiter,
            pool,
            settings: Arc::new(settings),
        })
    }
}

/// A paid Gemini key needs a budget. A free key has no cost, so it does not.
fn providers(ai: &AiConfig) -> Result<HashMap<String, Provider>, ApiError> {
    let mut providers = HashMap::new();
    let has_budget = ai.budget.daily_micros > 0 && ai.budget.monthly_micros > 0;
    match &ai.gemini_key {
        Some(key) if has_budget || !ai.gemini_paid => {
            let provider = Provider {
                chat: Arc::new(Gemini::new(key).map_err(ApiError::internal)?),
                free: !ai.gemini_paid,
                notice: (!ai.gemini_paid).then(|| FREE_TIER_NOTICE.to_owned()),
            };
            providers.insert("gemini".to_owned(), provider);
        }
        Some(_) => tracing::warn!("Gemini is off: a paid key needs an AI budget"),
        None => tracing::info!("Gemini is off: no key is set"),
    }
    if ai.fake {
        let provider = Provider {
            chat: Arc::new(Fake {
                delay: Duration::from_millis(40),
            }),
            free: true,
            notice: None,
        };
        providers.insert("fake".to_owned(), provider);
    }
    Ok(providers)
}
