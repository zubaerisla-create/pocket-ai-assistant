use utoipa::OpenApi;

use crate::{
    error::ErrorBody,
    http::health,
    modules::{
        auth::handlers as auth, catalog::handlers as catalog,
        conversations::handlers as conversations, generation::handlers as generation,
        knowledge::handlers as knowledge, research::Step, speech::handlers as speech,
        usage::handlers as usage, users::handlers as users,
    },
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
        users::remove,
        catalog::models,
        usage::my_usage,
        conversations::list,
        conversations::create,
        conversations::open,
        conversations::messages,
        generation::send,
        generation::status,
        generation::events,
        generation::cancel,
        knowledge::memories,
        knowledge::remember,
        knowledge::forget,
        knowledge::documents,
        knowledge::add_document,
        knowledge::remove_document,
        speech::speak,
        speech::hear,
        speech::voice
    ),
    components(schemas(ErrorBody, Step))
)]
struct ApiDoc;

pub fn document_json() -> Result<String, serde_json::Error> {
    ApiDoc::openapi().to_pretty_json()
}
