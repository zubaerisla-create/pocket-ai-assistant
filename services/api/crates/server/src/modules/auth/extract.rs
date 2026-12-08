use std::convert::Infallible;

use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, Method, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use super::token;
use crate::{error::ApiError, state::AppState};

pub const CSRF_HEADER: &str = "x-csrf-token";

/// A handler that takes this cannot run without a login.
pub struct CurrentUser {
    pub id: Uuid,
    pub session_id: Uuid,
    pub email_verified: bool,
    pub token: String,
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let raw = cookie(&parts.headers, state.settings.cookie_name())
            .ok_or(ApiError::Unauthorized)?
            .to_owned();
        let user = state
            .auth
            .session(&raw)
            .await?
            .ok_or(ApiError::Unauthorized)?;
        // The token is hashed first, so comparing leaks nothing useful.
        if !is_safe(&parts.method)
            && header_text(&parts.headers, CSRF_HEADER).map(token::hash)
                != Some(token::hash(&token::csrf_for(&raw)))
        {
            return Err(ApiError::BadCsrf);
        }
        Ok(Self {
            id: user.user_id,
            session_id: user.session_id,
            email_verified: user.email_verified,
            token: raw,
        })
    }
}

/// Reads the logged-in user when present, or `None` for a guest.
pub struct OptionalUser(pub Option<CurrentUser>);

impl FromRequestParts<AppState> for OptionalUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        match CurrentUser::from_request_parts(parts, state).await {
            Ok(user) => Ok(Self(Some(user))),
            Err(ApiError::Unauthorized) => Ok(Self(None)),
            Err(error) => Err(error),
        }
    }
}

pub struct Client {
    pub ip: String,
    pub user_agent: Option<String>,
}

impl FromRequestParts<AppState> for Client {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &AppState) -> Result<Self, Infallible> {
        Ok(Self {
            // Our proxy replaces this header, so clients cannot set it.
            ip: header_text(&parts.headers, "x-forwarded-for")
                .unwrap_or("unknown")
                .to_owned(),
            user_agent: header_text(&parts.headers, header::USER_AGENT.as_str())
                .map(|text| text.chars().take(200).collect()),
        })
    }
}

/// Changes must come from our own site. This also protects login, which has
/// no session yet.
pub async fn same_origin(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let allowed = is_safe(request.method())
        || header_text(request.headers(), header::ORIGIN.as_str())
            == Some(state.settings.public_origin.as_str());
    if allowed {
        next.run(request).await
    } else {
        ApiError::BadCsrf.into_response()
    }
}

fn is_safe(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

pub(crate) fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}
