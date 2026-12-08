use utoipa::OpenApi;

use crate::{
    error::ErrorBody,
    http::health,
    modules::{
        admin, auth::handlers as auth, catalog::handlers as catalog,
        conversations::handlers as conversations, generation::handlers as generation, keys,
        keys::openai, knowledge::handlers as knowledge, learning::handlers as learning,
        research::Step, speech::handlers as speech, usage::handlers as usage,
        users::handlers as users,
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
        generation::guest_status,
        generation::guest_send,
        generation::guest_cancel,
        knowledge::memories,
        knowledge::remember,
        knowledge::forget,
        knowledge::documents,
        knowledge::add_document,
        knowledge::remove_document,
        speech::speak,
        speech::hear,
        speech::voice,
        learning::rate,
        keys::list_keys,
        keys::create_key,
        keys::revoke_key,
        openai::openai_models,
        openai::chat_completions,
        admin::overview,
        admin::users,
        admin::update_user,
        admin::delete_user,
        admin::log_out_user,
        admin::verify_user,
        admin::reset_usage,
        admin::site,
        admin::update_site,
        admin::plan,
        admin::update_plan,
        admin::learned,
        admin::forget_learned,
        admin::models::providers,
        admin::models::save_key,
        admin::models::offered,
        admin::models::add_model,
        admin::models::update_model
    ),
    components(schemas(ErrorBody, Step))
)]
struct ApiDoc;

pub fn document_json() -> Result<String, serde_json::Error> {
    ApiDoc::openapi().to_pretty_json()
}
