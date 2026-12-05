#![allow(clippy::unwrap_used)] // Test code: a failed unwrap is a failed test.

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{Request, Response, StatusCode},
};
use http_body_util::BodyExt;
use server::{
    app,
    config::{AiConfig, WebSettings},
    db,
    mail::Mailer,
    state::AppState,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use tower::ServiceExt;

fn app(pool: PgPool) -> Router {
    let settings = WebSettings {
        public_origin: "http://localhost:8080".into(),
        allowed_countries: ["BD".to_owned()].into(),
        admin_email: "admin@x.com".into(),
    };
    let mailer = Mailer::memory("Test", "http://localhost:8080");
    let state = AppState::new(pool, settings, mailer, &AiConfig::default(), "Test").unwrap();
    app::router(state, Duration::from_secs(5))
}

/// Nothing listens on port 1, so this database is always down.
fn dead_pool() -> PgPool {
    PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(300))
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap()
}

async fn send(app: Router, method: &str, path: &str) -> Response<Body> {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("x-request-id", "from-client")
        .body(Body::empty())
        .unwrap();
    app.oneshot(request).await.unwrap()
}

async fn json(response: Response<Body>) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn ready_when_database_is_up(pool: PgPool) {
    let response = send(app(pool), "GET", "/health/ready").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["status"], "ok");
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn migrations_run_twice_and_enable_citext(pool: PgPool) {
    db::migrate(&pool).await.unwrap();
    let same: bool = sqlx::query_scalar("SELECT 'A@x.com'::citext = 'a@X.com'::citext")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(same);
}

#[tokio::test]
async fn database_down_means_alive_but_not_ready() {
    let live = send(app(dead_pool()), "GET", "/health/live").await;
    assert_eq!(live.status(), StatusCode::OK);

    let ready = send(app(dead_pool()), "GET", "/health/ready").await;
    assert_eq!(ready.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json(ready).await["error"]["code"], "unavailable");
}

#[tokio::test]
async fn errors_share_one_format_and_request_id() {
    let response = send(app(dead_pool()), "GET", "/nope").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    let id = response.headers()["x-request-id"]
        .to_str()
        .unwrap()
        .to_owned();
    assert_ne!(id, "from-client");

    let body = json(response).await;
    assert_eq!(body["error"]["code"], "not_found");
    assert_eq!(body["error"]["request_id"], id);
}

#[tokio::test]
async fn wrong_method_is_rejected_and_lists_allowed_ones() {
    let response = send(app(dead_pool()), "POST", "/health/live").await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert!(response.headers().contains_key("allow"));
    assert_eq!(json(response).await["error"]["code"], "method_not_allowed");
}
