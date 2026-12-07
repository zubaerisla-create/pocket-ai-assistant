use std::{collections::HashMap, sync::Arc, time::Duration};

use ai::{
    EmbeddingProvider, HearingProvider, SpeechChain, SpeechProvider,
    azure::Azure,
    fake::Fake,
    gemini::Gemini,
    local::{Ollama, OllamaEmbed, Piper, Whisper},
};
use sqlx::PgPool;

use crate::{
    config::{AiConfig, WebSettings},
    error::ApiError,
    mail::Mailer,
    modules::{
        auth::{limiter::Limiter, service::AuthService},
        catalog::{Catalog, Provider},
        generation::service::{GenerationService, Identity},
        knowledge::service::Knowledge,
        learning::Learning,
        news::News,
        research::Research,
        search::Search,
        usage::UsageService,
    },
};

/// The same number as in the database.
const LOCAL_CONTEXT_TOKENS: u32 = 8192;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub auth: AuthService,
    pub catalog: Catalog,
    pub usage: UsageService,
    pub generation: GenerationService,
    pub knowledge: Knowledge,
    pub learning: Learning,
    pub limiter: Limiter,
    pub speech: Option<Arc<dyn SpeechProvider>>,
    pub hearing: Option<Arc<dyn HearingProvider>>,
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
        let embedder = embedder(ai)?;
        let knowledge = Knowledge::new(pool.clone(), embedder.clone());
        let learning = Learning::new(pool.clone(), embedder.clone());
        let generation = GenerationService::new(
            pool.clone(),
            catalog.clone(),
            usage.clone(),
            News::new(),
            Research::new(ai.local.search_url.as_deref().map(Search::new), embedder),
            knowledge.clone(),
            learning.clone(),
            Identity {
                name: brand.to_owned(),
                maker: ai.maker.clone(),
            },
            crate::modules::generation::service::default_times(),
        );
        let limiter = Limiter::default();
        Ok(Self {
            auth: AuthService::new(pool.clone(), mailer, limiter.clone())?,
            catalog,
            usage,
            generation,
            knowledge,
            learning,
            limiter,
            speech: speech(ai)?,
            hearing: hearing(ai)?,
            pool,
            settings: Arc::new(settings),
        })
    }
}

fn embedder(ai: &AiConfig) -> Result<Option<Arc<dyn EmbeddingProvider>>, ApiError> {
    Ok(match &ai.local.embed {
        Some((url, model)) => Some(Arc::new(
            OllamaEmbed::new(url, model).map_err(ApiError::internal)?,
        )),
        None => None,
    })
}

fn hearing(ai: &AiConfig) -> Result<Option<Arc<dyn HearingProvider>>, ApiError> {
    Ok(match &ai.local.hearing_url {
        Some(url) => Some(Arc::new(Whisper::new(url).map_err(ApiError::internal)?)),
        None => None,
    })
}

/// Azure's natural voice first, then our own voice for when Azure's free
/// characters run out. Gemini with free keys only: the budget does not count
/// what speech costs yet.
fn speech(ai: &AiConfig) -> Result<Option<Arc<dyn SpeechProvider>>, ApiError> {
    let mut voices: Vec<Arc<dyn SpeechProvider>> = Vec::new();
    if let Some((key, region)) = &ai.azure_speech {
        let azure = Azure::new(key, region).map_err(ApiError::internal)?;
        voices.push(Arc::new(azure));
    }
    if let Some(url) = &ai.local.speech_url {
        voices.push(Arc::new(Piper::new(url).map_err(ApiError::internal)?));
    } else if let Some(key) = &ai.gemini_key
        && !ai.gemini_paid
    {
        voices.push(Arc::new(Gemini::new(key).map_err(ApiError::internal)?));
    }
    Ok(match voices.len() {
        0 => None,
        1 => voices.pop(),
        _ => Some(Arc::new(SpeechChain(voices))),
    })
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
                slow: false,
                notice: (!ai.gemini_paid)
                    .then(|| crate::modules::catalog::FREE_GEMINI_NOTICE.to_owned()),
            };
            providers.insert("gemini".to_owned(), provider);
        }
        Some(_) => tracing::warn!("Gemini is off: a paid key needs an AI budget"),
        None => tracing::info!("Gemini is off: no key is set"),
    }
    if let Some((url, model)) = &ai.local.chat {
        let ollama = Ollama::new(url, model, LOCAL_CONTEXT_TOKENS).map_err(ApiError::internal)?;
        let provider = Provider {
            chat: Arc::new(ollama),
            free: true,
            slow: true,
            notice: None,
        };
        providers.insert("local".to_owned(), provider);
    }
    if ai.fake {
        let provider = Provider {
            chat: Arc::new(Fake {
                delay: Duration::from_millis(40),
            }),
            free: true,
            slow: false,
            notice: None,
        };
        providers.insert("fake".to_owned(), provider);
    }
    Ok(providers)
}
