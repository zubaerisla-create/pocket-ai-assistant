use ai::ProviderError;
use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    modules::auth::{extract::CurrentUser, limiter::Rule},
    state::AppState,
    validate::Validator,
};

const MAX_CHARS: usize = 400;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/speech", post(speak))
        .route("/speech/heard", post(hear))
        .route("/speech/settings", get(voice))
}

#[derive(Deserialize, ToSchema)]
pub struct SpeechRequest {
    text: String,
}

#[derive(Serialize, ToSchema)]
pub struct Speech {
    /// A WAV file in base64.
    audio: String,
}

#[utoipa::path(post, path = "/api/v1/speech", request_body = SpeechRequest,
    responses((status = 200, body = Speech), (status = 429, body = ErrorBody),
              (status = 503, body = ErrorBody)))]
pub async fn speak(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<SpeechRequest>,
) -> Result<Json<Speech>, ApiError> {
    if !user.email_verified {
        return Err(ApiError::EmailNotVerified);
    }
    let mut check = Validator::default();
    let text = check.text("text", &body.text, 1, MAX_CHARS);
    check.finish()?;
    let provider = state.speech.as_ref().ok_or(ApiError::Unavailable)?;
    if !state.catalog.is_on().await? {
        return Err(ApiError::AiOff);
    }
    let key = user.id.to_string();
    state.limiter.check(Rule::SPEECH, &key)?;
    state.limiter.check(Rule::SPEECH_DAY, &key)?;
    // Banglish read by a Bangla voice, in Bangla letters, sounds like a Bangla speaker.
    let text = super::bangla::letters(&state.catalog, user.id, &text)
        .await
        .unwrap_or(text);
    let audio = provider.speak(&text).await.map_err(|error| {
        tracing::warn!(%error, "speech failed");
        match error {
            ProviderError::RateLimited => ApiError::QuotaExceeded,
            _ => ApiError::Unavailable,
        }
    })?;
    Ok(Json(Speech { audio }))
}

#[derive(Serialize, ToSchema)]
pub struct VoiceSettings {
    /// This server can turn speech into text, so the browser need not.
    hears: bool,
}

#[utoipa::path(get, path = "/api/v1/speech/settings",
    responses((status = 200, body = VoiceSettings)))]
pub async fn voice(State(state): State<AppState>, _user: CurrentUser) -> Json<VoiceSettings> {
    Json(VoiceSettings {
        hears: state.hearing.is_some(),
    })
}

#[derive(Deserialize, ToSchema)]
pub struct HearRequest {
    /// Recorded sound in base64.
    audio: String,
    /// "bn" or "en".
    language: String,
}

#[derive(Serialize, ToSchema)]
pub struct HeardText {
    text: String,
}

#[utoipa::path(post, path = "/api/v1/speech/heard", request_body = HearRequest,
    responses((status = 200, body = HeardText), (status = 429, body = ErrorBody),
              (status = 503, body = ErrorBody)))]
pub async fn hear(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<HearRequest>,
) -> Result<Json<HeardText>, ApiError> {
    if !user.email_verified {
        return Err(ApiError::EmailNotVerified);
    }
    let audio = STANDARD.decode(&body.audio).unwrap_or_default();
    let mut check = Validator::default();
    check.require("audio", !audio.is_empty(), "Record something first.");
    check.require(
        "language",
        matches!(body.language.as_str(), "bn" | "en"),
        "Choose Bangla or English.",
    );
    check.finish()?;
    let provider = state.hearing.as_ref().ok_or(ApiError::Unavailable)?;
    if !state.catalog.is_on().await? {
        return Err(ApiError::AiOff);
    }
    let key = user.id.to_string();
    state.limiter.check(Rule::HEARING, &key)?;
    state.limiter.check(Rule::HEARING_DAY, &key)?;
    let text = provider
        .hear(audio, &body.language)
        .await
        .map_err(|error| {
            tracing::warn!(%error, "hearing failed");
            ApiError::Unavailable
        })?;
    Ok(Json(HeardText { text }))
}
