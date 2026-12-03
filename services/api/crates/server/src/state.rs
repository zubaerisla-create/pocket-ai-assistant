use std::sync::Arc;

use sqlx::PgPool;

use crate::{
    config::WebSettings, error::ApiError, mail::Mailer, modules::auth::service::AuthService,
};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub auth: AuthService,
    pub settings: Arc<WebSettings>,
}

impl AppState {
    pub fn new(pool: PgPool, settings: WebSettings, mailer: Mailer) -> Result<Self, ApiError> {
        Ok(Self {
            auth: AuthService::new(pool.clone(), mailer)?,
            pool,
            settings: Arc::new(settings),
        })
    }
}
