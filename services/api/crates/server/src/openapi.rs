use utoipa::OpenApi;

use crate::{
    error::ErrorBody,
    http::health,
    modules::{auth::handlers as auth, users::handlers as users},
};

#[derive(OpenApi)]
#[openapi(
    info(title = "AI assistant API", version = "1"),
    paths(
        health::live,
        health::ready,
        auth::register,
        auth::login,
        auth::logout,
        auth::logout_all,
        auth::csrf,
        auth::verify_email,
        auth::resend_verification,
        auth::forgot_password,
        auth::reset_password,
        auth::change_password,
        auth::sessions,
        auth::end_session,
        users::me,
        users::update,
        users::remove
    ),
    components(schemas(ErrorBody))
)]
struct ApiDoc;

pub fn document_json() -> Result<String, serde_json::Error> {
    ApiDoc::openapi().to_pretty_json()
}
