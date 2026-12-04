use std::time::Duration;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    http::{HeaderValue, header},
    middleware,
    routing::get,
};
use tower_http::{
    catch_panic::CatchPanicLayer, set_header::SetResponseHeaderLayer, trace::TraceLayer,
};
use tracing::Level;

use crate::{
    error::ApiError,
    http::{health, middleware as own},
    modules::{
        admin, auth, catalog, conversations, generation, keys, knowledge, learning, speech, usage,
        users,
    },
    state::AppState,
};

const MAX_BODY_BYTES: usize = 256 * 1024;

pub fn router(state: AppState, request_timeout: Duration) -> Router {
    let api = Router::new()
        .merge(auth::handlers::routes())
        .merge(users::handlers::routes())
        .merge(catalog::handlers::routes())
        .merge(usage::handlers::routes())
        .merge(conversations::handlers::routes())
        .merge(generation::handlers::routes())
        .merge(knowledge::handlers::routes())
        .merge(learning::handlers::routes())
        .merge(keys::routes())
        .merge(admin::routes())
        .merge(speech::handlers::routes())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::extract::same_origin,
        ))
        // Other apps send a key, not cookies, so they need no same-site check.
        .merge(keys::openai::routes());
    let routes = Router::new()
        .nest("/api/v1", api)
        .route("/health/live", get(health::live))
        .route("/health/ready", get(health::ready))
        .with_state(state);
    with_common_layers(routes, request_timeout)
}

/// The last layer added runs first.
fn with_common_layers(routes: Router, request_timeout: Duration) -> Router {
    routes
        .fallback(async || ApiError::NotFound)
        .method_not_allowed_fallback(async || ApiError::MethodNotAllowed)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(CatchPanicLayer::custom(own::on_panic))
        .layer(middleware::from_fn_with_state(
            request_timeout,
            own::timeout,
        ))
        .layer(
            TraceLayer::new_for_http()
                // The path only: a query string could hold private text.
                .make_span_with(|request: &Request| {
                    let id = request
                        .extensions()
                        .get::<own::RequestId>()
                        .map_or("", |id| id.0.as_str());
                    tracing::info_span!(
                        "request",
                        request_id = id,
                        method = %request.method(),
                        path = request.uri().path()
                    )
                })
                .on_response(tower_http::trace::DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(middleware::from_fn(own::request_id))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    use super::*;

    async fn call(routes: Router, path: &str) -> (StatusCode, String) {
        let app = with_common_layers(routes, Duration::from_millis(50));
        let request = Request::get(path).body(Body::empty()).unwrap();
        let response = app.oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(bytes.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn a_panic_becomes_a_safe_error() {
        async fn explode() {
            panic!("secret detail")
        }
        let (status, body) = call(Router::new().route("/", get(explode)), "/").await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(body.contains("\"internal\""));
        assert!(!body.contains("secret detail"));
    }

    #[tokio::test]
    async fn a_slow_request_times_out() {
        let slow = get(async || tokio::time::sleep(Duration::from_secs(5)).await);
        let (status, body) = call(Router::new().route("/", slow), "/").await;
        assert_eq!(status, StatusCode::GATEWAY_TIMEOUT);
        assert!(body.contains("\"timeout\""));
    }
}
