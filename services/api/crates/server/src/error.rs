use std::{collections::BTreeMap, fmt::Display};

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    #[error("The request is not in the right format.")]
    BadRequest,
    #[error("This link is wrong, used or too old.")]
    BadLink,
    #[error("The email or password is wrong.")]
    BadCredentials,
    #[error("Please log in.")]
    Unauthorized,
    #[error("This request did not come from our site. Reload and try again.")]
    BadCsrf,
    #[error("Please confirm your email first.")]
    EmailNotVerified,
    #[error("You have used your 4 free messages. Log in or create an account to continue.")]
    GuestLimitReached,
    #[error("This model is not available to you.")]
    ModelNotAvailable,
    #[error("Your message is too long.")]
    MessageTooLong,
    #[error("An answer is already being written. Wait or stop it first.")]
    Busy,
    #[error(
        "You have used today's limit. It starts again at midnight UTC (6 am in Bangladesh). An admin can raise it."
    )]
    QuotaExceeded,
    #[error("The AI is turned off right now.")]
    AiOff,
    #[error("This page or item does not exist.")]
    NotFound,
    #[error("This method is not allowed here.")]
    MethodNotAllowed,
    #[error("The request is too large.")]
    TooLarge,
    #[error("Please fix the marked fields.")]
    Invalid(BTreeMap<String, String>),
    #[error("Too many tries. Please wait.")]
    TooManyRequests { retry_after_seconds: u64 },
    #[error("The request took too long.")]
    Timeout,
    #[error("The service is not available right now.")]
    Unavailable,
    #[error("Something went wrong on our side.")]
    Internal,
}

impl ApiError {
    /// Logs the cause and hides it from the client.
    pub fn internal(cause: impl Display) -> Self {
        tracing::error!(%cause, "internal error");
        Self::Internal
    }

    fn parts(&self) -> (StatusCode, &'static str) {
        match self {
            Self::BadRequest => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::BadLink => (StatusCode::BAD_REQUEST, "bad_link"),
            Self::BadCredentials => (StatusCode::UNAUTHORIZED, "bad_credentials"),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::BadCsrf => (StatusCode::FORBIDDEN, "bad_csrf"),
            Self::EmailNotVerified => (StatusCode::FORBIDDEN, "email_not_verified"),
            Self::GuestLimitReached => (StatusCode::FORBIDDEN, "guest_limit_reached"),
            Self::ModelNotAvailable => (StatusCode::UNPROCESSABLE_ENTITY, "model_not_available"),
            Self::MessageTooLong => (StatusCode::UNPROCESSABLE_ENTITY, "message_too_long"),
            Self::Busy => (StatusCode::CONFLICT, "busy"),
            Self::QuotaExceeded => (StatusCode::TOO_MANY_REQUESTS, "quota_exceeded"),
            Self::AiOff => (StatusCode::SERVICE_UNAVAILABLE, "ai_off"),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Self::MethodNotAllowed => (StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed"),
            Self::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
            Self::Invalid(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
            Self::TooManyRequests { .. } => (StatusCode::TOO_MANY_REQUESTS, "too_many_requests"),
            Self::Timeout => (StatusCode::GATEWAY_TIMEOUT, "timeout"),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }

    /// Adds the request ID to the body. Called by the request ID middleware.
    #[must_use]
    pub fn with_request_id(self, request_id: &str) -> Response {
        let (status, code) = self.parts();
        let message = self.to_string();
        let retry_after = match self {
            Self::TooManyRequests {
                retry_after_seconds,
            } => Some(retry_after_seconds),
            _ => None,
        };
        let fields = match self {
            Self::Invalid(fields) => fields,
            _ => BTreeMap::new(),
        };
        let body = ErrorBody {
            error: ErrorDetail {
                code: code.to_owned(),
                message,
                fields,
                request_id: request_id.to_owned(),
            },
        };
        let mut response = (status, Json(body)).into_response();
        if let Some(seconds) = retry_after {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::PoolTimedOut | sqlx::Error::Io(_) => {
                tracing::error!(%error, "database is not reachable");
                Self::Unavailable
            }
            error => Self::internal(error),
        }
    }
}

/// Leaves the body empty and attaches the error. The request ID middleware
/// turns it into JSON.
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut response = self.parts().0.into_response();
        response.extensions_mut().insert(self);
        response
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ErrorDetail {
    /// Stable code for programs.
    pub code: String,
    /// Text for people.
    pub message: String,
    /// Problems by field name.
    pub fields: BTreeMap<String, String>,
    /// Matches the server log.
    pub request_id: String,
}
