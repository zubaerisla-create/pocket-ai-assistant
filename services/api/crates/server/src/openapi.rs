use utoipa::OpenApi;

use crate::{error::ErrorBody, http::health};

#[derive(OpenApi)]
#[openapi(
    info(title = "AI assistant API", version = "1"),
    paths(health::live, health::ready),
    components(schemas(ErrorBody))
)]
struct ApiDoc;

pub fn document_json() -> Result<String, serde_json::Error> {
    ApiDoc::openapi().to_pretty_json()
}
