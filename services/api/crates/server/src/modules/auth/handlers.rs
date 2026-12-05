use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderName, StatusCode, header},
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

pub use super::repo::SessionInfo;
use super::{
    extract::{Client, CurrentUser},
    password,
    service::NewUser,
    token,
};
use crate::{
    error::{ApiError, ErrorBody},
    http::body::JsonBody,
    state::AppState,
    validate::Validator,
};

type SetCookie = [(HeaderName, String); 1];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/logout-all", post(logout_all))
        .route("/auth/csrf", get(csrf))
        .route("/auth/verify-email", post(verify_email))
        .route("/auth/resend-verification", post(resend_verification))
        .route("/auth/forgot-password", post(forgot_password))
        .route("/auth/reset-password", post(reset_password))
        .route("/auth/sessions", get(sessions))
        .route("/auth/sessions/{id}", delete(end_session))
        .route("/me/password", post(change_password))
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterRequest {
    email: String,
    password: String,
    display_name: String,
    /// Two-letter country code.
    country: String,
    /// Must be true.
    is_adult: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct EmailRequest {
    email: String,
}

#[derive(Deserialize, ToSchema)]
pub struct LinkRequest {
    token: String,
}

#[derive(Deserialize, ToSchema)]
pub struct ResetRequest {
    token: String,
    password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

#[derive(Serialize, ToSchema)]
pub struct CsrfToken {
    csrf_token: String,
}

#[derive(Serialize, ToSchema)]
pub struct SessionList {
    items: Vec<SessionInfo>,
}

#[utoipa::path(post, path = "/api/v1/auth/register", request_body = RegisterRequest,
    responses((status = 202), (status = 422, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn register(
    State(state): State<AppState>,
    client: Client,
    JsonBody(body): JsonBody<RegisterRequest>,
) -> Result<StatusCode, ApiError> {
    let country = body.country.trim().to_uppercase();
    let mut check = Validator::default();
    let email = check.email("email", &body.email);
    let display_name = check.text("display_name", &body.display_name, 1, 80);
    check.password("password", &body.password, &email);
    check.require(
        "country",
        state.settings.allowed_countries.contains(&country),
        "We are not available in this country yet.",
    );
    check.require(
        "email",
        crate::modules::admin::signups_open(&state.pool).await?,
        "Sign-up is closed right now. Please try again later.",
    );
    check.require("is_adult", body.is_adult, "You must be 18 or older.");
    check.finish()?;
    state
        .auth
        .register(
            NewUser {
                email,
                password: body.password,
                display_name,
                country,
            },
            &client.ip,
        )
        .await?;
    Ok(StatusCode::ACCEPTED)
}

#[utoipa::path(post, path = "/api/v1/auth/login", request_body = LoginRequest,
    responses((status = 204), (status = 401, body = ErrorBody), (status = 429, body = ErrorBody)))]
pub async fn login(
    State(state): State<AppState>,
    client: Client,
    JsonBody(body): JsonBody<LoginRequest>,
) -> Result<(StatusCode, SetCookie), ApiError> {
    if body.password.len() > password::MAX_LENGTH * 4 || body.email.len() > 254 {
        return Err(ApiError::BadCredentials);
    }
    let token = state
        .auth
        .login(
            body.email.trim(),
            body.password,
            &client.ip,
            client.user_agent.as_deref(),
        )
        .await?;
    let cookie = state.settings.session_cookie(token.as_str());
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]))
}

#[utoipa::path(post, path = "/api/v1/auth/logout", responses((status = 204)))]
pub async fn logout(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<(StatusCode, SetCookie), ApiError> {
    state.auth.end_session(user.id, user.session_id).await?;
    Ok(cleared(&state))
}

#[utoipa::path(post, path = "/api/v1/auth/logout-all", responses((status = 204)))]
pub async fn logout_all(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<(StatusCode, SetCookie), ApiError> {
    state.auth.end_all_sessions(user.id).await?;
    Ok(cleared(&state))
}

pub fn cleared(state: &AppState) -> (StatusCode, SetCookie) {
    let cookie = state.settings.clear_cookie();
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)])
}

#[utoipa::path(get, path = "/api/v1/auth/csrf", responses((status = 200, body = CsrfToken)))]
pub async fn csrf(user: CurrentUser) -> Json<CsrfToken> {
    Json(CsrfToken {
        csrf_token: token::csrf_for(&user.token),
    })
}

#[utoipa::path(post, path = "/api/v1/auth/verify-email", request_body = LinkRequest,
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn verify_email(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<LinkRequest>,
) -> Result<StatusCode, ApiError> {
    state.auth.verify_email(&body.token).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/v1/auth/resend-verification", responses((status = 202)))]
pub async fn resend_verification(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<StatusCode, ApiError> {
    state.auth.resend_verification(user.id).await?;
    Ok(StatusCode::ACCEPTED)
}

#[utoipa::path(post, path = "/api/v1/auth/forgot-password", request_body = EmailRequest,
    responses((status = 202), (status = 429, body = ErrorBody)))]
pub async fn forgot_password(
    State(state): State<AppState>,
    client: Client,
    JsonBody(body): JsonBody<EmailRequest>,
) -> Result<StatusCode, ApiError> {
    let mut check = Validator::default();
    let email = check.email("email", &body.email);
    check.finish()?;
    state.auth.forgot_password(email, &client.ip)?;
    Ok(StatusCode::ACCEPTED)
}

#[utoipa::path(post, path = "/api/v1/auth/reset-password", request_body = ResetRequest,
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn reset_password(
    State(state): State<AppState>,
    client: Client,
    JsonBody(body): JsonBody<ResetRequest>,
) -> Result<StatusCode, ApiError> {
    let mut check = Validator::default();
    check.password("password", &body.password, "");
    check.finish()?;
    state
        .auth
        .reset_password(&body.token, body.password, &client.ip)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/v1/me/password", request_body = ChangePasswordRequest,
    responses((status = 204), (status = 401, body = ErrorBody)))]
pub async fn change_password(
    State(state): State<AppState>,
    user: CurrentUser,
    client: Client,
    JsonBody(body): JsonBody<ChangePasswordRequest>,
) -> Result<(StatusCode, SetCookie), ApiError> {
    let mut check = Validator::default();
    check.password("new_password", &body.new_password, "");
    check.finish()?;
    let token = state
        .auth
        .change_password(
            user.id,
            body.current_password,
            body.new_password,
            client.user_agent.as_deref(),
        )
        .await?;
    let cookie = state.settings.session_cookie(token.as_str());
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]))
}

#[utoipa::path(get, path = "/api/v1/auth/sessions", responses((status = 200, body = SessionList)))]
pub async fn sessions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<SessionList>, ApiError> {
    let items = state.auth.sessions(user.id, user.session_id).await?;
    Ok(Json(SessionList { items }))
}

#[utoipa::path(delete, path = "/api/v1/auth/sessions/{id}", params(("id" = Uuid, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn end_session(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.auth.end_session(user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
