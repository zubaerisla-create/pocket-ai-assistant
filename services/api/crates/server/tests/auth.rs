#![allow(clippy::unwrap_used)] // Test code: a failed unwrap is a failed test.

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use server::{
    app,
    config::{AiConfig, WebSettings},
    db,
    mail::Mailer,
    state::AppState,
};
use sqlx::PgPool;
use tower::ServiceExt;

const ORIGIN: &str = "http://localhost:8080";
const PASSWORD: &str = "a long password";

struct Reply {
    status: StatusCode,
    cookie: Option<String>,
    retry_after: bool,
    body: Value,
}

#[derive(Clone)]
struct Site {
    app: Router,
    mailer: Mailer,
}

#[derive(Clone, Default)]
struct Login {
    cookie: String,
    csrf: String,
}

impl Site {
    fn new(pool: PgPool) -> Self {
        let settings = WebSettings {
            public_origin: ORIGIN.into(),
            allowed_countries: ["BD".to_owned()].into(),
            admin_email: "admin@x.com".into(),
        };
        let mailer = Mailer::memory("Test", ORIGIN);
        let state =
            AppState::new(pool, settings, mailer.clone(), &AiConfig::default(), "Test").unwrap();
        Self {
            app: app::router(state, Duration::from_secs(20)),
            mailer,
        }
    }

    async fn raw(
        &self,
        method: &str,
        path: &str,
        origin: Option<&str>,
        login: &Login,
        body: Value,
    ) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header("content-type", "application/json")
            .header("cookie", &login.cookie)
            .header("x-csrf-token", &login.csrf);
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        let request = request.body(Body::from(body.to_string())).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let cookie = response
            .headers()
            .get("set-cookie")
            .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned());
        let retry_after = response.headers().contains_key("retry-after");
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Reply {
            status,
            cookie,
            retry_after,
            body,
        }
    }

    async fn call(&self, method: &str, path: &str, login: &Login, body: Value) -> Reply {
        self.raw(method, path, Some(ORIGIN), login, body).await
    }

    async fn register(&self, email: &str) -> Reply {
        let body = json!({"email": email, "password": PASSWORD, "display_name": "Test",
                          "country": "bd", "is_adult": true});
        self.call("POST", "/auth/register", &Login::default(), body)
            .await
    }

    async fn try_login(&self, email: &str, password: &str) -> Reply {
        let body = json!({"email": email, "password": password});
        self.call("POST", "/auth/login", &Login::default(), body)
            .await
    }

    async fn csrf_for(&self, cookie: String) -> Login {
        let mut login = Login {
            cookie,
            csrf: String::new(),
        };
        let reply = self.call("GET", "/auth/csrf", &login, Value::Null).await;
        login.csrf = reply.body["csrf_token"].as_str().unwrap().to_owned();
        login
    }

    async fn login(&self, email: &str, password: &str) -> Login {
        let reply = self.try_login(email, password).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        self.csrf_for(reply.cookie.unwrap()).await
    }

    async fn user(&self, email: &str) -> Login {
        assert_eq!(self.register(email).await.status, StatusCode::ACCEPTED);
        self.login(email, PASSWORD).await
    }

    async fn status(&self, login: &Login) -> StatusCode {
        self.call("GET", "/me", login, Value::Null).await.status
    }

    fn last_link_token(&self) -> String {
        let body = self.mailer.sent().last().unwrap().body.clone();
        let after = body.split_once('#').unwrap().1;
        after.split_whitespace().next().unwrap().to_owned()
    }
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn register_verify_login_logout(pool: PgPool) {
    let site = Site::new(pool);
    let login = site.user("me@example.com").await;
    let me = site.call("GET", "/me", &login, Value::Null).await;
    assert_eq!(me.body["email"], "me@example.com");
    assert_eq!(me.body["country"], "BD");
    assert_eq!(me.body["email_verified"], false);
    assert!(me.body.get("password_hash").is_none());

    let body = json!({"token": site.last_link_token()});
    let none = Login::default();
    let first = site
        .call("POST", "/auth/verify-email", &none, body.clone())
        .await;
    assert_eq!(first.status, StatusCode::NO_CONTENT);
    let again = site.call("POST", "/auth/verify-email", &none, body).await;
    assert_eq!(again.body["error"]["code"], "bad_link");
    let me = site.call("GET", "/me", &login, Value::Null).await;
    assert_eq!(me.body["email_verified"], true);

    let out = site.call("POST", "/auth/logout", &login, Value::Null).await;
    assert_eq!(out.cookie.unwrap(), "session=");
    assert_eq!(site.status(&login).await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn replies_do_not_show_which_emails_exist(pool: PgPool) {
    let site = Site::new(pool);
    assert_eq!(
        site.register("me@example.com").await.status,
        StatusCode::ACCEPTED
    );
    let taken = site.register("ME@example.com").await;
    assert_eq!(taken.status, StatusCode::ACCEPTED);
    assert!(site.mailer.sent()[1].body.contains("already have"));

    let wrong = site.try_login("me@example.com", "wrong password").await;
    let unknown = site.try_login("you@example.com", "wrong password").await;
    assert_eq!(wrong.status, unknown.status);
    assert_eq!(
        wrong.body["error"]["message"],
        unknown.body["error"]["message"]
    );

    for email in ["me@example.com", "you@example.com"] {
        let reply = site
            .call(
                "POST",
                "/auth/forgot-password",
                &Login::default(),
                json!({"email": email}),
            )
            .await;
        assert_eq!(reply.status, StatusCode::ACCEPTED);
    }
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn bad_sign_ups_list_every_problem(pool: PgPool) {
    let site = Site::new(pool);
    let body = json!({"email": "nope", "password": "short", "display_name": " ",
                      "country": "US", "is_adult": false});
    let reply = site
        .call("POST", "/auth/register", &Login::default(), body)
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    let fields = reply.body["error"]["fields"].as_object().unwrap();
    assert_eq!(fields.len(), 5);
    let broken = site
        .call("POST", "/auth/register", &Login::default(), json!([1]))
        .await;
    assert_eq!(broken.body["error"]["code"], "bad_request");
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn anyone_signs_up_until_the_admin_closes_it(pool: PgPool) {
    let site = Site::new(pool.clone());
    assert_eq!(
        site.register("first@example.com").await.status,
        StatusCode::ACCEPTED
    );
    sqlx::query("UPDATE site_settings SET signups_open = false")
        .execute(&pool)
        .await
        .unwrap();
    let reply = site.register("second@example.com").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(reply.body["error"]["fields"]["email"].is_string());
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn other_sites_and_missing_csrf_are_refused(pool: PgPool) {
    let site = Site::new(pool);
    let login = site.user("me@example.com").await;
    for origin in [None, Some("https://evil.example")] {
        let reply = site
            .raw("POST", "/auth/logout", origin, &login, Value::Null)
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }
    let other = site.user("other@example.com").await;
    for csrf in [String::new(), other.csrf] {
        let bad = Login {
            csrf,
            ..login.clone()
        };
        let reply = site.call("POST", "/auth/logout", &bad, Value::Null).await;
        assert_eq!(reply.body["error"]["code"], "bad_csrf");
    }
    assert_eq!(site.status(&login).await, StatusCode::OK);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn protected_routes_need_a_login(pool: PgPool) {
    let site = Site::new(pool);
    let fake = Login {
        cookie: "session=0000".into(),
        csrf: "x".into(),
    };
    for (method, path) in [
        ("GET", "/me"),
        ("PATCH", "/me"),
        ("DELETE", "/me"),
        ("POST", "/me/password"),
        ("GET", "/auth/csrf"),
        ("GET", "/auth/sessions"),
        ("POST", "/auth/logout"),
        ("POST", "/auth/logout-all"),
        ("POST", "/auth/resend-verification"),
        (
            "DELETE",
            "/auth/sessions/0198c0de-0000-7000-8000-000000000000",
        ),
    ] {
        for login in [&Login::default(), &fake] {
            let reply = site.call(method, path, login, json!({})).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        }
    }
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn one_user_cannot_end_another_users_session(pool: PgPool) {
    let site = Site::new(pool);
    let a = site.user("a@example.com").await;
    let b = site.user("b@example.com").await;
    let list = site.call("GET", "/auth/sessions", &b, Value::Null).await;
    let items = list.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["current"], true);
    let path = format!("/auth/sessions/{}", items[0]["id"].as_str().unwrap());

    let reply = site.call("DELETE", &path, &a, Value::Null).await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(site.status(&b).await, StatusCode::OK);
    let reply = site.call("DELETE", &path, &b, Value::Null).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(site.status(&b).await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn reset_ends_every_login(pool: PgPool) {
    let site = Site::new(pool);
    let login = site.user("me@example.com").await;
    let none = Login::default();
    site.call(
        "POST",
        "/auth/forgot-password",
        &none,
        json!({"email": "me@example.com"}),
    )
    .await;
    for _ in 0..100 {
        if site.mailer.sent().len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let token = site.last_link_token();
    let body = json!({"token": token, "password": "another password"});
    let reply = site
        .call("POST", "/auth/reset-password", &none, body.clone())
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let again = site.call("POST", "/auth/reset-password", &none, body).await;
    assert_eq!(again.status, StatusCode::BAD_REQUEST);

    assert_eq!(site.status(&login).await, StatusCode::UNAUTHORIZED);
    let old = site.try_login("me@example.com", PASSWORD).await;
    assert_eq!(old.status, StatusCode::UNAUTHORIZED);
    site.login("me@example.com", "another password").await;
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn changing_the_password_keeps_only_this_login(pool: PgPool) {
    let site = Site::new(pool);
    let here = site.user("me@example.com").await;
    let there = site.login("me@example.com", PASSWORD).await;
    let body = |old: &str| json!({"current_password": old, "new_password": "another password"});
    let wrong = site
        .call("POST", "/me/password", &here, body("wrong"))
        .await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    let reply = site
        .call("POST", "/me/password", &here, body(PASSWORD))
        .await;
    let fresh = site.csrf_for(reply.cookie.unwrap()).await;

    assert_eq!(site.status(&fresh).await, StatusCode::OK);
    assert_eq!(site.status(&here).await, StatusCode::UNAUTHORIZED);
    assert_eq!(site.status(&there).await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn logout_all_works_everywhere(pool: PgPool) {
    let site = Site::new(pool);
    let a = site.user("me@example.com").await;
    let b = site.login("me@example.com", PASSWORD).await;
    site.call("POST", "/auth/logout-all", &a, Value::Null).await;
    assert_eq!(site.status(&a).await, StatusCode::UNAUTHORIZED);
    assert_eq!(site.status(&b).await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn expired_and_disabled_logins_stop_working(pool: PgPool) {
    let site = Site::new(pool.clone());
    let login = site.user("me@example.com").await;
    for (break_it, repair) in [
        (
            "UPDATE sessions SET expires_at = now()",
            "UPDATE sessions SET expires_at = now() + interval '1 day'",
        ),
        (
            "UPDATE sessions SET idle_expires_at = now()",
            "UPDATE sessions SET idle_expires_at = now() + interval '1 day'",
        ),
        (
            "UPDATE users SET disabled_at = now()",
            "UPDATE users SET disabled_at = NULL",
        ),
    ] {
        sqlx::query(break_it).execute(&pool).await.unwrap();
        assert_eq!(
            site.status(&login).await,
            StatusCode::UNAUTHORIZED,
            "{break_it}"
        );
        sqlx::query(repair).execute(&pool).await.unwrap();
        assert_eq!(site.status(&login).await, StatusCode::OK);
    }
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn deleting_the_account_frees_the_email(pool: PgPool) {
    let site = Site::new(pool);
    let login = site.user("me@example.com").await;
    let wrong = site
        .call("DELETE", "/me", &login, json!({"password": "wrong"}))
        .await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    let reply = site
        .call("DELETE", "/me", &login, json!({"password": PASSWORD}))
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(site.status(&login).await, StatusCode::UNAUTHORIZED);
    site.user("me@example.com").await;
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn password_guessing_is_slowed(pool: PgPool) {
    let site = Site::new(pool);
    for _ in 0..10 {
        let reply = site.try_login("me@example.com", "guess").await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }
    let reply = site.try_login("me@example.com", "guess").await;
    assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(reply.retry_after);
}

#[sqlx::test(migrator = "db::MIGRATOR")]
async fn database_holds_no_readable_secrets(pool: PgPool) {
    let site = Site::new(pool.clone());
    let login = site.user("me@example.com").await;
    let raw = login.cookie.split_once('=').unwrap().1;
    let dump: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(s::text, '') FROM sessions s)
             || (SELECT string_agg(t::text, '') FROM one_time_tokens t)
             || (SELECT string_agg(u::text, '') FROM users u)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for secret in [raw, &site.last_link_token(), PASSWORD] {
        assert!(!dump.contains(secret));
    }
}
