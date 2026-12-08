#![allow(clippy::unwrap_used)] // Test code: a failed unwrap is a failed test.

use std::{sync::Arc, time::Duration};

use axum::{
    Router,
    body::Body,
    http::{Request, Response, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use server::{
    app,
    config::{AiConfig, Budget, WebSettings},
    db,
    mail::Mailer,
    modules::{auth::token, usage::UsageService},
    state::AppState,
};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const ORIGIN: &str = "http://localhost:8080";

struct Site {
    app: Router,
    state: AppState,
    pool: PgPool,
}

#[derive(Clone)]
struct User {
    id: Uuid,
    token: String,
}

impl Site {
    fn new(pool: PgPool) -> Self {
        let settings = WebSettings {
            public_origin: ORIGIN.into(),
            allowed_countries: ["BD".to_owned()].into(),
            admin_email: "admin@x.com".into(),
        };
        let ai = AiConfig {
            fake: true,
            ..AiConfig::default()
        };
        let mailer = Mailer::memory("Test", ORIGIN);
        let state = AppState::new(pool.clone(), settings, mailer, &ai, "Test").unwrap();
        let app = app::router(state.clone(), Duration::from_secs(20));
        Self { app, state, pool }
    }

    async fn user(&self, email: &str) -> User {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO users (email, password_hash, display_name, country, email_verified_at)
             VALUES ($1::text::citext, 'x', 'T', 'BD', now()) RETURNING id",
        )
        .bind(email)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let token = format!("token-{email}");
        sqlx::query(
            "INSERT INTO sessions (user_id, token_hash, idle_expires_at, expires_at)
             VALUES ($1, $2, now() + interval '1 day', now() + interval '1 day')",
        )
        .bind(id)
        .bind(token::hash(&token))
        .execute(&self.pool)
        .await
        .unwrap();
        User { id, token }
    }

    async fn raw(
        &self,
        user: &User,
        method: &str,
        path: &str,
        key: &str,
        body: Value,
    ) -> Response<Body> {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header("content-type", "application/json")
            .header("origin", ORIGIN)
            .header("cookie", format!("session={}", user.token))
            .header("x-csrf-token", token::csrf_for(&user.token))
            .header("idempotency-key", key)
            .body(Body::from(body.to_string()))
            .unwrap();
        self.app.clone().oneshot(request).await.unwrap()
    }

    async fn json(
        &self,
        user: &User,
        method: &str,
        path: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let response = self.raw(user, method, path, "", body).await;
        (response.status(), parse(&read(response).await))
    }

    async fn chat(&self, user: &User) -> String {
        let (status, body) = self.json(user, "POST", "/conversations", Value::Null).await;
        assert_eq!(status, StatusCode::CREATED);
        body["id"].as_str().unwrap().to_owned()
    }

    async fn model(&self, remote_id: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM ai_models WHERE remote_id = $1")
            .bind(remote_id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn send(&self, user: &User, chat: &str, text: &str, key: &str) -> Response<Body> {
        let body = json!({"text": text, "model_id": self.model("fake").await});
        self.raw(
            user,
            "POST",
            &format!("/conversations/{chat}/messages"),
            key,
            body,
        )
        .await
    }

    async fn messages(&self, user: &User, chat: &str) -> Vec<Value> {
        let path = format!("/conversations/{chat}/messages");
        let (_, body) = self.json(user, "GET", &path, Value::Null).await;
        body["items"].as_array().unwrap().clone()
    }

    async fn running(&self) -> Uuid {
        sqlx::query_scalar("SELECT id FROM generations WHERE status = 'running'")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    async fn wait_for_status(&self, user: &User, id: Uuid, wanted: &str) {
        for _ in 0..200 {
            let path = format!("/generations/{id}");
            let (_, body) = self.json(user, "GET", &path, Value::Null).await;
            if body["status"] == wanted {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("never became {wanted}");
    }
}

async fn read(response: Response<Body>) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

fn names(events: &str) -> Vec<&str> {
    events
        .lines()
        .filter_map(|line| line.strip_prefix("event: "))
        .collect()
}

fn text_of(events: &str) -> String {
    events
        .lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .filter_map(|data| parse(data)["text"].as_str().map(str::to_owned))
        .collect()
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn an_answer_streams_is_saved_and_remembers_the_chat(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let events = read(site.send(&user, &chat, "Hello  there", "key-00001").await).await;
    let names = names(&events);
    assert_eq!(names[0], "started");
    assert!(names.iter().filter(|name| **name == "delta").count() > 3);
    assert_eq!(*names.last().unwrap(), "completed");

    let saved = site.messages(&user, &chat).await;
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[1]["status"], "complete");
    assert_eq!(saved[1]["text"], text_of(&events));

    let next = read(site.send(&user, &chat, "Again", "key-00002").await).await;
    assert!(text_of(&next).contains("Messages I can see: 3"));
    let (_, list) = site.json(&user, "GET", "/conversations", Value::Null).await;
    assert_eq!(list["items"][0]["title"], "Hello there");
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn closing_the_tab_does_not_lose_the_answer(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    drop(site.send(&user, &chat, "Hello", "key-00001").await);
    let id = site.running().await;
    site.wait_for_status(&user, id, "complete").await;
    let saved = site.messages(&user, &chat).await;
    assert!(
        saved[1]["text"]
            .as_str()
            .unwrap()
            .contains("You wrote: Hello")
    );

    // Reconnect in the middle: only events after number 2.
    let path = format!("/api/v1/generations/{id}/events");
    let request = Request::get(path)
        .header("cookie", format!("session={}", user.token))
        .header("last-event-id", "2")
        .body(Body::empty())
        .unwrap();
    let events = read(site.app.clone().oneshot(request).await.unwrap()).await;
    assert!(!names(&events).contains(&"started"));
    assert!(events.contains("id: 3"));
    assert!(names(&events).contains(&"completed"));
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn stop_keeps_the_text_and_can_be_repeated(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let response = site.send(&user, &chat, "[long]", "key-00001").await;
    let id = site.running().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    for _ in 0..2 {
        let path = format!("/generations/{id}/cancel");
        let (status, _) = site.json(&user, "POST", &path, Value::Null).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let events = read(response).await;
    assert_eq!(*names(&events).last().unwrap(), "cancelled");
    let saved = site.messages(&user, &chat).await;
    assert_eq!(saved[1]["status"], "cancelled");
    assert!(saved[1]["text"].as_str().unwrap().starts_with("word0"));
    assert_eq!(saved[1]["text"], text_of(&events));
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn provider_failures_are_shown_and_text_is_kept(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    for (text, code, has_text) in [
        ("[fail]", "provider_refused", false),
        ("[break]", "provider_failed", true),
    ] {
        let events = read(site.send(&user, &chat, text, &format!("key-{code}")).await).await;
        assert_eq!(
            names(&events)
                .iter()
                .filter(|name| **name == "error")
                .count(),
            1
        );
        assert!(events.contains(code));
        let saved = site.messages(&user, &chat).await;
        let last = saved.last().unwrap();
        assert_eq!(last["status"], "failed");
        assert_eq!(!last["text"].as_str().unwrap().is_empty(), has_text);
    }
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn a_model_out_of_tokens_hands_the_answer_to_the_next(pool: PgPool) {
    let site = Site::new(pool.clone());
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    // Nothing else to try: the person is told.
    let events = read(site.send(&user, &chat, "[busy] hi", "key-busy-1").await).await;
    assert!(events.contains("provider_busy"), "{events}");

    sqlx::query(
        "WITH m AS (INSERT INTO ai_models
                        (provider_code, remote_id, name, sort_order, context_tokens, max_output_tokens)
                    VALUES ('fake', 'fake-2', 'Second', 10, 8192, 1024) RETURNING id),
              p AS (INSERT INTO model_prices SELECT id, '2026-01-01', 0, 0, 0 FROM m)
         INSERT INTO plan_models SELECT 'free', id FROM m",
    )
    .execute(&pool)
    .await
    .unwrap();
    let events = read(
        site.send(&user, &chat, "[busy] hi again", "key-busy-2")
            .await,
    )
    .await;
    assert_eq!(*names(&events).last().unwrap(), "completed", "{events}");
    assert!(events.contains("Switched to Second"));
    assert!(text_of(&events).contains("test answer"));
    let model: String = sqlx::query_scalar(
        "SELECT a.remote_id FROM messages m JOIN ai_models a ON a.id = m.model_id
         WHERE m.role = 'assistant' ORDER BY m.created_at DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(model, "fake-2");
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn sending_twice_starts_one_answer_and_a_second_must_wait(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let first = site.send(&user, &chat, "[long]", "key-00001").await;
    let same = site.send(&user, &chat, "[long]", "key-00001").await;
    assert_eq!(same.status(), StatusCode::OK);
    assert_eq!(site.messages(&user, &chat).await.len(), 2);

    let other = site.send(&user, &chat, "x", "key-00002").await;
    assert_eq!(other.status(), StatusCode::CONFLICT);
    let second = site.chat(&user).await;
    assert_eq!(
        site.send(&user, &second, "[long]", "key-00003")
            .await
            .status(),
        StatusCode::OK
    );
    let third = site.chat(&user).await;
    assert_eq!(
        site.send(&user, &third, "x", "key-00004").await.status(),
        StatusCode::CONFLICT
    );
    drop(first);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn people_cannot_touch_each_others_chats(pool: PgPool) {
    let site = Site::new(pool);
    let a = site.user("a@x.com").await;
    let b = site.user("b@x.com").await;
    let chat = site.chat(&a).await;
    let stream = site.send(&a, &chat, "[long]", "key-00001").await;
    let id = site.running().await;
    for (method, path) in [
        ("GET", format!("/conversations/{chat}")),
        ("GET", format!("/conversations/{chat}/messages")),
        ("GET", format!("/generations/{id}")),
        ("GET", format!("/generations/{id}/events")),
        ("POST", format!("/generations/{id}/cancel")),
    ] {
        let (status, _) = site.json(&b, method, &path, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    let reply = site.send(&b, &chat, "x", "key-00002").await;
    assert_eq!(reply.status(), StatusCode::NOT_FOUND);
    let (_, list) = site.json(&b, "GET", "/conversations", Value::Null).await;
    assert_eq!(list["items"], json!([]));
    site.wait_for_status(&a, id, "running").await;
    drop(stream);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn bad_models_switches_and_messages_are_refused(pool: PgPool) {
    let site = Site::new(pool.clone());
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let path = format!("/conversations/{chat}/messages");
    let post = async |text: String, model: Uuid, key: &str| {
        let response = site
            .raw(
                &user,
                "POST",
                &path,
                key,
                json!({"text": text, "model_id": model}),
            )
            .await;
        parse(&read(response).await)["error"]["code"].clone()
    };
    let fake = site.model("fake").await;
    let gemini = site.model("gemini-3.8-flash").await;
    // Gemini has no key or budget here.
    assert_eq!(
        post("x".into(), gemini, "key-00001").await,
        "model_not_available"
    );
    assert_eq!(
        post("x".into(), Uuid::nil(), "key-00002").await,
        "model_not_available"
    );
    assert_eq!(post("  ".into(), fake, "key-00003").await, "invalid");
    assert_eq!(
        post("a".repeat(16_001), fake, "key-00004").await,
        "message_too_long"
    );
    assert_eq!(post("x".into(), fake, "short").await, "bad_request");

    for (off, on, code) in [
        (
            "UPDATE ai_switch SET enabled = false",
            "UPDATE ai_switch SET enabled = true",
            "ai_off",
        ),
        (
            "UPDATE ai_providers SET enabled = false",
            "UPDATE ai_providers SET enabled = true",
            "model_not_available",
        ),
        (
            "UPDATE ai_models SET enabled = false",
            "UPDATE ai_models SET enabled = true",
            "model_not_available",
        ),
        (
            "UPDATE users SET email_verified_at = NULL",
            "UPDATE users SET email_verified_at = now()",
            "email_not_verified",
        ),
    ] {
        sqlx::query(off).execute(&pool).await.unwrap();
        assert_eq!(post("x".into(), fake, "key-00005").await, code);
        sqlx::query(on).execute(&pool).await.unwrap();
    }
    let (_, models) = site.json(&user, "GET", "/models", Value::Null).await;
    assert_eq!(models["items"].as_array().unwrap().len(), 1);
    assert!(site.messages(&user, &chat).await.is_empty());
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn twenty_requests_at_once_cannot_overspend(pool: PgPool) {
    let site = Site::new(pool.clone());
    let user = site.user("a@x.com").await;
    let budget = Budget {
        daily_micros: 10_000_000,
        monthly_micros: 10_000_000,
    };
    let usage = Arc::new(UsageService::new(pool.clone(), budget));
    // The free plan allows 50,000 a day, so only 5 of these fit.
    let mut tasks = Vec::new();
    for _ in 0..20 {
        let (usage, pool) = (usage.clone(), pool.clone());
        tasks.push(tokio::spawn(async move {
            let mut tx = pool.begin().await.unwrap();
            let ok = usage
                .reserve(&mut tx, user.id, "gemini", 10_000, 0, chrono::Utc::now())
                .await
                .is_ok();
            if ok {
                tx.commit().await.unwrap();
            }
            ok
        }));
    }
    let mut passed = 0;
    for task in tasks {
        passed += u32::from(task.await.unwrap());
    }
    assert_eq!(passed, 5);
    let most: i64 = sqlx::query_scalar("SELECT max(reserved_micros) FROM spend_periods")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(most, 50_000);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn no_budget_means_no_paid_calls(pool: PgPool) {
    let site = Site::new(pool.clone());
    let user = site.user("a@x.com").await;
    let mut tx = pool.begin().await.unwrap();
    let result = site
        .state
        .usage
        .reserve(&mut tx, user.id, "gemini", 1, 0, chrono::Utc::now())
        .await;
    assert_eq!(
        result.unwrap_err().to_string(),
        "The AI is turned off right now."
    );
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn money_is_settled_once(pool: PgPool) {
    let site = Site::new(pool.clone());
    // Reservations need a budget, so prices stay tiny and the budget is not zero.
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    read(site.send(&user, &chat, "Hello", "key-00001").await).await;
    let (records, reserved): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM usage_records), (SELECT sum(reserved_micros)::bigint FROM spend_periods)",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!((records, reserved), (1, 0));
    let (_, usage) = site.json(&user, "GET", "/me/usage", Value::Null).await;
    assert_eq!(usage["requests_today"], 1);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn a_dead_servers_answer_is_closed_and_charged(pool: PgPool) {
    let site = Site::new(pool.clone());
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let stream = site.send(&user, &chat, "[hang]", "key-00001").await;
    let id = site.running().await;
    // As if this server had died while holding 700 micros. The real task still
    // renews its lease each second, which can undo this, so try more than once.
    sqlx::query("UPDATE generations SET reserved_micros = 700")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE spend_periods SET reserved_micros = 700")
        .execute(&pool)
        .await
        .unwrap();
    let mut closed = 0;
    for _ in 0..20 {
        sqlx::query("UPDATE generations SET lease_expires_at = now() - interval '1 second'")
            .execute(&pool)
            .await
            .unwrap();
        closed = site.state.generation.sweep().await.unwrap();
        if closed > 0 {
            break;
        }
    }
    assert_eq!(closed, 1);
    assert_eq!(site.state.generation.sweep().await.unwrap(), 0);
    site.wait_for_status(&user, id, "interrupted").await;
    assert_eq!(
        site.messages(&user, &chat).await[1]["status"],
        "interrupted"
    );
    let totals: (i64, i64) =
        sqlx::query_as("SELECT max(reserved_micros), min(spent_micros) FROM spend_periods")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(totals, (0, 700));
    // The old task ends later and must not charge again.
    site.state.generation.cancel(user.id, id).await.unwrap();
    read(stream).await;
    let spent: i64 = sqlx::query_scalar("SELECT max(spent_micros) FROM spend_periods")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(spent, 700);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn shutdown_saves_what_was_written(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let stream = site.send(&user, &chat, "[long]", "key-00001").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    site.state.generation.shutdown().await;
    assert!(read(stream).await.contains("interrupted"));
    let saved = site.messages(&user, &chat).await;
    assert_eq!(saved[1]["status"], "interrupted");
    assert!(!saved[1]["text"].as_str().unwrap().is_empty());
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn old_chats_come_in_pages(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    for number in 0..3 {
        let chat = site.chat(&user).await;
        read(
            site.send(
                &user,
                &chat,
                &format!("chat {number}"),
                &format!("key-0000{number}"),
            )
            .await,
        )
        .await;
    }
    let (_, first) = site
        .json(&user, "GET", "/conversations?limit=2", Value::Null)
        .await;
    assert_eq!(first["items"][0]["title"], "chat 2");
    let path = format!(
        "/conversations?limit=2&cursor={}",
        first["next_cursor"].as_str().unwrap()
    );
    let (_, second) = site.json(&user, "GET", &path, Value::Null).await;
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
    assert_eq!(second["next_cursor"], Value::Null);
    let (status, _) = site
        .json(&user, "GET", "/conversations?cursor=junk", Value::Null)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn deleting_the_account_erases_chats(pool: PgPool) {
    let site = Site::new(pool.clone());
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    read(site.send(&user, &chat, "private words", "key-00001").await).await;
    let mut db = pool.acquire().await.unwrap();
    server::modules::conversations::service::erase_all(&mut db, user.id)
        .await
        .unwrap();
    let left: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM conversations), (SELECT count(*) FROM messages),
                (SELECT count(*) FROM usage_records)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, (0, 0, 1));
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn speech_needs_a_login_a_real_text_and_a_provider(pool: PgPool) {
    struct Voice;
    #[async_trait::async_trait]
    impl ai::SpeechProvider for Voice {
        async fn speak(&self, text: &str) -> Result<String, ai::ProviderError> {
            if text == "busy" {
                return Err(ai::ProviderError::RateLimited);
            }
            Ok("UklGRg==".to_owned())
        }
    }
    let mut site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let hello = json!({"text": "hello"});
    let (status, _) = site.json(&user, "POST", "/speech", hello.clone()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    site.state.speech = Some(Arc::new(Voice));
    site.app = app::router(site.state.clone(), Duration::from_secs(20));
    let (status, body) = site.json(&user, "POST", "/speech", hello.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["audio"], "UklGRg==");
    let (status, _) = site
        .json(&user, "POST", "/speech", json!({"text": "busy"}))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let long = json!({"text": "x".repeat(401)});
    let (status, _) = site.json(&user, "POST", "/speech", long).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let stranger = User {
        id: user.id,
        token: "wrong".into(),
    };
    let (status, _) = site.json(&stranger, "POST", "/speech", hello).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn hearing_needs_sound_a_known_language_and_a_provider(pool: PgPool) {
    struct Ear;
    #[async_trait::async_trait]
    impl ai::HearingProvider for Ear {
        async fn hear(&self, audio: Vec<u8>, language: &str) -> Result<String, ai::ProviderError> {
            Ok(format!("{language} {}", audio.len()))
        }
    }
    let mut site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let good = json!({"audio": "QUJD", "language": "bn"});
    let (status, _) = site
        .json(&user, "POST", "/speech/heard", good.clone())
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let (_, body) = site
        .json(&user, "GET", "/speech/settings", Value::Null)
        .await;
    assert_eq!(body["hears"], false);

    site.state.hearing = Some(Arc::new(Ear));
    site.app = app::router(site.state.clone(), Duration::from_secs(20));
    let (status, body) = site
        .json(&user, "POST", "/speech/heard", good.clone())
        .await;
    assert_eq!((status, &body["text"]), (StatusCode::OK, &json!("bn 3")));
    for bad in [
        json!({"audio": "!", "language": "bn"}),
        json!({"audio": "QUJD", "language": "xx"}),
    ] {
        let (status, _) = site.json(&user, "POST", "/speech/heard", bad).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let stranger = User {
        id: user.id,
        token: "wrong".to_owned(),
    };
    let (status, _) = site.json(&stranger, "POST", "/speech/heard", good).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn each_step_is_shown_live_and_saved_with_the_answer(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let events = read(
        site.send(&user, &chat, "Remember that my bike is red.", "key-00001")
            .await,
    )
    .await;
    let first = names(&events);
    assert_eq!(first[..3], ["started", "step", "step"]);
    assert!(events.contains("\"id\":\"route\""));
    assert!(events.contains("Saved to your memory"));
    assert_eq!(*first.last().unwrap(), "completed");
    let (_, memories) = site.json(&user, "GET", "/memories", Value::Null).await;
    assert_eq!(memories["items"][0]["text"], "my bike is red");

    // The saved memory is found again, numbered as a source.
    let events = read(
        site.send(&user, &chat, "What colour is my bike?", "key-00002")
            .await,
    )
    .await;
    assert!(names(&events).contains(&"sources"));
    assert!(events.contains("\"quality\":\"yours\""));
    let saved = site.messages(&user, &chat).await;
    let steps: Vec<&str> = saved[3]["activity"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        steps,
        ["route", "local", "retrieve", "verify", "write", "check"]
    );
    assert_eq!(saved[3]["activity"]["sources"][0]["title"], "Your memory");

    // A finished answer replays its steps too.
    let id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM generations ORDER BY started_at DESC LIMIT 1",
    )
    .fetch_one(&site.pool)
    .await
    .unwrap();
    // A new server has no live events, only what was saved.
    let fresh = Site::new(site.pool.clone());
    let request = Request::get(format!("/api/v1/generations/{id}/events"))
        .header("cookie", format!("session={}", user.token))
        .body(Body::empty())
        .unwrap();
    let replay = read(fresh.app.clone().oneshot(request).await.unwrap()).await;
    assert_eq!(names(&replay).iter().filter(|n| **n == "step").count(), 6);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn memory_and_documents_belong_to_their_owner(pool: PgPool) {
    let site = Site::new(pool);
    let me = site.user("a@x.com").await;
    let other = site.user("b@x.com").await;
    let (status, memory) = site
        .json(&me, "POST", "/memories", json!({"text": "I like tea"}))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = site
        .json(&me, "POST", "/memories", json!({"text": "  "}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let text = "Our office opens at nine in the morning and closes at five. ".repeat(30);
    let (status, document) = site
        .json(
            &me,
            "POST",
            "/documents",
            json!({"title": "Office", "text": text}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let chunks: i64 = sqlx::query_scalar("SELECT count(*) FROM document_chunks")
        .fetch_one(&site.pool)
        .await
        .unwrap();
    assert!(chunks >= 2);

    for path in [
        format!("/memories/{}", memory["id"].as_str().unwrap()),
        format!("/documents/{}", document["id"].as_str().unwrap()),
    ] {
        let (status, _) = site.json(&other, "DELETE", &path, Value::Null).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = site.json(&me, "DELETE", &path, Value::Null).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (_, list) = site.json(&me, "GET", "/documents", Value::Null).await;
    assert_eq!(list["items"], json!([]));
}

/// A request from another app: a key and no cookies.
async fn with_key(
    site: &Site,
    key: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, String) {
    let request = Request::builder()
        .method(method)
        .uri(format!("/api/v1{path}"))
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {key}"))
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = site.app.clone().oneshot(request).await.unwrap();
    (response.status(), read(response).await)
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn the_assistant_says_who_it_is(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let questions = [
        ("Who are you?", "I'm Test"),
        ("tumi ke?", "Ami Test"),
        ("তুমি কে?", "আমি Test"),
    ];
    for (number, (question, wanted)) in questions.into_iter().enumerate() {
        let key = format!("key-0000{number}");
        let events = read(site.send(&user, &chat, question, &key).await).await;
        let text = text_of(&events);
        assert!(text.starts_with(wanted), "{question}: {text}");
        assert!(!text.contains("test answer"), "the AI was asked: {text}");
    }
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn failed_answers_do_not_count_and_tokens_have_a_limit(pool: PgPool) {
    let site = Site::new(pool.clone());
    let user = site.user("a@x.com").await;
    let chat = site.chat(&user).await;
    let events = read(site.send(&user, &chat, "[fail] hello", "key-00001").await).await;
    assert_eq!(*names(&events).last().unwrap(), "error");
    let (_, usage) = site.json(&user, "GET", "/me/usage", Value::Null).await;
    assert_eq!(usage["requests_today"], 0);
    assert_eq!(usage["tokens_today"], 0);

    read(site.send(&user, &chat, "hello", "key-00002").await).await;
    let (_, usage) = site.json(&user, "GET", "/me/usage", Value::Null).await;
    assert_eq!(usage["requests_today"], 1);
    assert!(usage["tokens_today"].as_i64().unwrap() > 0);
    assert_eq!(usage["tokens_per_day"], 200_000);
    assert!(usage["resets_at"].is_string());

    sqlx::query("UPDATE users SET daily_token_limit = 10 WHERE id = $1")
        .bind(user.id)
        .execute(&pool)
        .await
        .unwrap();
    let response = site.send(&user, &chat, "hello again", "key-00003").await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(read(response).await.contains("today's limit"));
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn only_the_admin_email_runs_the_site(pool: PgPool) {
    let site = Site::new(pool);
    let admin = site.user("admin@x.com").await;
    let other = site.user("b@x.com").await;
    // An old role gives nothing: only ADMIN_EMAIL counts.
    sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
        .bind(other.id)
        .execute(&site.pool)
        .await
        .unwrap();
    let (status, _) = site.json(&other, "GET", "/admin/users", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, me) = site.json(&other, "GET", "/me", Value::Null).await;
    assert_eq!(me["is_admin"], false);
    let (_, me) = site.json(&admin, "GET", "/me", Value::Null).await;
    assert_eq!(me["is_admin"], true);

    let (status, list) = site.json(&admin, "GET", "/admin/users", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["items"].as_array().unwrap().len(), 2);
    assert_eq!(list["items"][0]["is_admin"], true);
    assert_eq!(list["items"][1]["is_admin"], false);
    assert_eq!(list["items"][1]["request_limit"], 100);

    let path = format!("/admin/users/{}", other.id);
    let change = json!({"disabled": false, "custom_request_limit": 1, "custom_token_limit": null});
    let (status, _) = site.json(&admin, "PATCH", &path, change).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let chat = site.chat(&other).await;
    read(site.send(&other, &chat, "hello", "key-00001").await).await;
    let response = site.send(&other, &chat, "hello again", "key-00002").await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);

    let (_, list) = site.json(&admin, "GET", "/admin/users", Value::Null).await;
    assert_eq!(list["items"][1]["requests_today"], 1);
    assert_eq!(list["items"][1]["custom_request_limit"], 1);
    let (_, overview) = site
        .json(&admin, "GET", "/admin/overview", Value::Null)
        .await;
    assert_eq!(overview["users"], 2);
    assert_eq!(overview["requests_today"], 1);

    let (status, _) = site
        .json(&admin, "POST", &format!("{path}/reset-usage"), Value::Null)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = site.json(&admin, "GET", "/admin/users", Value::Null).await;
    assert_eq!(list["items"][1]["requests_today"], 0);

    let myself = format!("/admin/users/{}", admin.id);
    let off = json!({"disabled": true, "custom_request_limit": null, "custom_token_limit": null});
    let (status, _) = site.json(&admin, "PATCH", &myself, off.clone()).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = site.json(&admin, "DELETE", &myself, Value::Null).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let plan = json!({"daily_request_limit": 7, "daily_token_limit": 5000});
    let (status, _) = site.json(&admin, "PUT", "/admin/plan", plan).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, plan) = site.json(&admin, "GET", "/admin/plan", Value::Null).await;
    assert_eq!(plan["daily_request_limit"], 7);

    let (_, open) = site.json(&admin, "GET", "/admin/site", Value::Null).await;
    assert_eq!(open["signups_open"], true);
    let closed = json!({"signups_open": false});
    let (status, _) = site.json(&admin, "PUT", "/admin/site", closed).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, open) = site.json(&admin, "GET", "/admin/site", Value::Null).await;
    assert_eq!(open["signups_open"], false);

    let (status, _) = site
        .json(&admin, "POST", &format!("{path}/logout"), Value::Null)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = site.json(&other, "GET", "/me", Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = site.json(&admin, "DELETE", &path, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = site.json(&admin, "DELETE", &path, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, overview) = site
        .json(&admin, "GET", "/admin/overview", Value::Null)
        .await;
    assert_eq!(overview["users"], 1);

    // The admin email gives nothing until it is confirmed.
    sqlx::query("UPDATE users SET email_verified_at = NULL WHERE id = $1")
        .bind(admin.id)
        .execute(&site.pool)
        .await
        .unwrap();
    let (status, _) = site.json(&admin, "GET", "/admin/users", Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn other_apps_use_the_assistant_with_a_key(pool: PgPool) {
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let (status, made) = site
        .json(&user, "POST", "/keys", json!({"name": "My bot"}))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let key = made["key"].as_str().unwrap().to_owned();
    assert!(key.starts_with("pk_"));
    let (_, keys) = site.json(&user, "GET", "/keys", Value::Null).await;
    assert_eq!(keys["items"][0]["prefix"], key[..11]);
    assert!(keys["items"][0].get("key").is_none());

    let (status, models) = with_key(&site, &key, "GET", "/openai/models", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse(&models)["data"][0]["id"], "pocket");

    let ask = json!({"model": "pocket", "messages": [
        {"role": "system", "content": "Be brief."},
        {"role": "user", "content": "Hi"},
        {"role": "assistant", "content": "Hello!"},
        {"role": "user", "content": [{"type": "text", "text": "How are you?"}]}
    ]});
    let (status, body) = with_key(&site, &key, "POST", "/openai/chat/completions", ask).await;
    assert_eq!(status, StatusCode::OK);
    let reply = parse(body.trim());
    let content = reply["choices"][0]["message"]["content"].as_str().unwrap();
    assert!(content.contains("You wrote: How are you?"), "{content}");
    assert!(content.contains("Messages I can see: 3"), "{content}");
    assert_eq!(reply["choices"][0]["finish_reason"], "stop");
    assert!(reply["usage"]["total_tokens"].as_i64().unwrap() > 0);

    let ask = json!({"stream": true, "messages": [{"role": "user", "content": "Hi"}]});
    let (status, body) = with_key(&site, &key, "POST", "/openai/chat/completions", ask).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("chat.completion.chunk"));
    assert!(body.trim_end().ends_with("data: [DONE]"));

    // Their chats stay out of the app's list, but count toward the limits.
    let (_, chats) = site.json(&user, "GET", "/conversations", Value::Null).await;
    assert!(chats["items"].as_array().unwrap().is_empty());
    let (_, usage) = site.json(&user, "GET", "/me/usage", Value::Null).await;
    assert_eq!(usage["requests_today"], 2);

    let path = format!("/keys/{}", made["id"].as_str().unwrap());
    let (status, _) = site.json(&user, "DELETE", &path, Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = with_key(&site, &key, "GET", "/openai/models", Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = with_key(&site, "pk_wrong", "GET", "/openai/models", Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn the_assistant_learns_and_forgets_bad_answers(pool: PgPool) {
    use server::modules::research::{SourceRef, router};
    let site = Site::new(pool);
    let user = site.user("a@x.com").await;
    let stranger = site.user("b@x.com").await;
    let chat = site.chat(&user).await;

    // Facts about the person go to their own memory.
    let events = read(
        site.send(&user, &chat, "My name is Rafi. Hello!", "key-00001")
            .await,
    )
    .await;
    assert!(events.contains("Learned something about you"));
    let (_, memories) = site.json(&user, "GET", "/memories", Value::Null).await;
    assert_eq!(memories["items"][0]["text"], "My name is Rafi");

    // A researched answer is kept and given again for the same question.
    let answer_id: Uuid = site.messages(&user, &chat).await[1]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let plan = router::plan("What is the capital of France?", false, true);
    let source = SourceRef {
        n: 1,
        title: "France".into(),
        url: Some("https://example.org/france".into()),
        site: "example.org".into(),
        published: None,
        quality: "trusted".into(),
    };
    let learning = &site.state.learning;
    learning
        .keep(
            answer_id,
            "What is the capital of France?",
            "The capital of France is Paris [1]. It is also its largest city.",
            &[source],
            plan,
        )
        .await
        .unwrap();
    let found = learning
        .recall("what is the capital of france", plan)
        .await
        .unwrap()
        .unwrap();
    assert!(found.same);
    assert!(found.answer.contains("Paris"));
    let related = learning
        .recall("What is the capital of France and how big is it?", plan)
        .await
        .unwrap()
        .unwrap();
    assert!(!related.same);

    // Only the owner rates an answer, and a bad rating stops its reuse.
    let path = format!("/messages/{answer_id}/rating");
    let (status, _) = site
        .json(&stranger, "POST", &path, json!({"rating": -1}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = site.json(&user, "POST", &path, json!({"rating": -1})).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(site.messages(&user, &chat).await[1]["rating"], -1);
    assert!(
        learning
            .recall("what is the capital of france", plan)
            .await
            .unwrap()
            .is_none()
    );
    site.json(&user, "POST", &path, json!({"rating": 1})).await;
    assert!(
        learning
            .recall("what is the capital of france", plan)
            .await
            .unwrap()
            .is_some()
    );

    let admin = site.user("admin@x.com").await;
    let (_, learned) = site
        .json(&admin, "GET", "/admin/learned", Value::Null)
        .await;
    let id = learned["items"][0]["id"].as_str().unwrap();
    assert_eq!(learned["items"][0]["good"], 1);
    let (status, _) = site
        .json(
            &admin,
            "DELETE",
            &format!("/admin/learned/{id}"),
            Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(
        learning
            .recall("what is the capital of france", plan)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn the_admin_gives_companies_keys_and_picks_their_models(pool: PgPool) {
    let site = Site::new(pool);
    let admin = site.user("admin@x.com").await;
    let other = site.user("b@x.com").await;
    let names = |models: &Value| -> Vec<String> {
        models["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|model| model["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let (status, _) = site
        .json(&other, "GET", "/admin/providers", Value::Null)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Without a key, a company's models stay out of the chat.
    let (status, list) = site
        .json(&admin, "GET", "/admin/providers", Value::Null)
        .await;
    assert_eq!(status, StatusCode::OK);
    let deepseek = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["code"] == "deepseek")
        .unwrap()
        .clone();
    assert_eq!(deepseek["ready"], false);
    assert_eq!(deepseek["takes_key"], true);
    assert_eq!(deepseek["key_hint"], Value::Null);
    let (_, models) = site.json(&other, "GET", "/models", Value::Null).await;
    assert!(!names(&models).contains(&"DeepSeek Chat".to_owned()));

    // A saved key (tried with the company on the admin page) brings them in.
    sqlx::query(
        "UPDATE ai_providers SET api_key = 'sk-test-deepseek-1234' WHERE code = 'deepseek'",
    )
    .execute(&site.pool)
    .await
    .unwrap();
    let (_, list) = site
        .json(&admin, "GET", "/admin/providers", Value::Null)
        .await;
    let text = list.to_string();
    assert!(
        !text.contains("sk-test-deepseek-1234"),
        "the key is never sent"
    );
    assert!(text.contains("sk-…1234"));
    let (_, models) = site.json(&other, "GET", "/models", Value::Null).await;
    assert!(names(&models).contains(&"DeepSeek Chat".to_owned()));
    assert!(names(&models).contains(&"DeepSeek Reasoner".to_owned()));

    // Hidden models leave the chat; added ones join it.
    let chat_id = deepseek["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["remote_id"] == "deepseek-chat")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _) = site
        .json(
            &admin,
            "PATCH",
            &format!("/admin/models/{chat_id}"),
            json!({"shown": false}),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = site
        .json(
            &admin,
            "POST",
            "/admin/providers/deepseek/models",
            json!({"remote_id": "deepseek-v9", "name": "DeepSeek V9"}),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = site
        .json(
            &admin,
            "POST",
            "/admin/providers/deepseek/models",
            json!({"remote_id": "has space", "name": ""}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, models) = site.json(&other, "GET", "/models", Value::Null).await;
    let shown = names(&models);
    assert!(!shown.contains(&"DeepSeek Chat".to_owned()));
    assert!(shown.contains(&"DeepSeek V9".to_owned()));

    // Removing the key takes them all out again.
    let (status, _) = site
        .json(
            &admin,
            "PUT",
            "/admin/providers/deepseek/key",
            json!({"api_key": ""}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, models) = site.json(&other, "GET", "/models", Value::Null).await;
    assert!(
        !names(&models)
            .iter()
            .any(|name| name.starts_with("DeepSeek"))
    );
    let (status, _) = site
        .json(
            &admin,
            "PUT",
            "/admin/providers/local/key",
            json!({"api_key": "x"}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Cloudflare's key works only with the account it belongs to.
    let (status, body) = site
        .json(
            &admin,
            "PUT",
            "/admin/providers/cloudflare/key",
            json!({"api_key": "cf-token-123456789"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body.to_string().contains("account_id"));
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn guests_get_four_free_messages_then_must_sign_in(pool: PgPool) {
    let site = Site::new(pool);
    let fake = site.model("fake").await;

    // Models and guest status work without logging in.
    let models_req = Request::get("/api/v1/models").body(Body::empty()).unwrap();
    let models_res = site.app.clone().oneshot(models_req).await.unwrap();
    assert_eq!(models_res.status(), StatusCode::OK);
    let models = parse(&read(models_res).await);
    assert_eq!(models["items"].as_array().unwrap().len(), 1);

    let status_of = |cookie: Option<&str>| {
        let app = site.app.clone();
        let cookie = cookie.map(str::to_owned);
        async move {
            let mut req = Request::get("/api/v1/guest/status");
            if let Some(c) = cookie {
                req = req.header("cookie", c);
            }
            let res = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            parse(&read(res).await)
        }
    };
    assert_eq!(status_of(None).await, json!({"used": 0, "limit": 4}));

    let mut guest_cookie = String::new();
    let mut history = Vec::new();
    for number in 1..=4 {
        let mut req = Request::builder()
            .method("POST")
            .uri("/api/v1/guest/messages")
            .header("content-type", "application/json")
            .header("origin", ORIGIN);
        if !guest_cookie.is_empty() {
            req = req.header("cookie", &guest_cookie);
        }
        let body = json!({
            "text": format!("Guest question {number}"),
            "model_id": fake,
            "history": history,
        });
        let res = site
            .app
            .clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        if number == 1 {
            let header = res
                .headers()
                .get("set-cookie")
                .expect("first guest message sets guest cookie")
                .to_str()
                .unwrap();
            guest_cookie = header.split(';').next().unwrap().to_owned();
            assert!(guest_cookie.starts_with("guest="));
        }
        let events = read(res).await;
        assert_eq!(*names(&events).last().unwrap(), "completed");
        let answer = text_of(&events);
        if number == 2 {
            assert!(answer.contains("Messages I can see: 3"));
        }
        history.push(json!({"role": "user", "text": format!("Guest question {number}")}));
        history.push(json!({"role": "assistant", "text": answer}));
        assert_eq!(
            status_of(Some(&guest_cookie)).await,
            json!({"used": number, "limit": 4})
        );
    }

    // The 5th message is blocked and tells the visitor to log in or sign up.
    let fifth_req = Request::builder()
        .method("POST")
        .uri("/api/v1/guest/messages")
        .header("content-type", "application/json")
        .header("origin", ORIGIN)
        .header("cookie", &guest_cookie)
        .body(Body::from(
            json!({"text": "One more", "model_id": fake}).to_string(),
        ))
        .unwrap();
    let fifth_res = site.app.clone().oneshot(fifth_req).await.unwrap();
    assert_eq!(fifth_res.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        parse(&read(fifth_res).await)["error"]["code"],
        "guest_limit_reached"
    );

    // An early provider failure refunds the guest slot.
    let fail_req = Request::builder()
        .method("POST")
        .uri("/api/v1/guest/messages")
        .header("content-type", "application/json")
        .header("origin", ORIGIN)
        .body(Body::from(
            json!({"text": "[fail]", "model_id": fake}).to_string(),
        ))
        .unwrap();
    let fail_res = site.app.clone().oneshot(fail_req).await.unwrap();
    let fresh_cookie = fail_res
        .headers()
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let fail_events = read(fail_res).await;
    assert!(fail_events.contains("provider_refused"));
    assert_eq!(
        status_of(Some(&fresh_cookie)).await,
        json!({"used": 0, "limit": 4})
    );
}
