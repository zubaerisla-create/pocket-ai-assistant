use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub enum Purpose {
    VerifyEmail,
    ResetPassword,
}

impl Purpose {
    fn as_str(self) -> &'static str {
        match self {
            Self::VerifyEmail => "verify_email",
            Self::ResetPassword => "reset_password",
        }
    }
}

pub struct Credentials {
    pub id: Uuid,
    pub email: String,
    pub password_hash: String,
    pub verified: bool,
}

pub struct SessionUser {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub email_verified: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SessionInfo {
    pub id: Uuid,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    /// True for the login that made this request.
    pub current: bool,
}

/// Returns None when the email is taken.
pub async fn insert_user(
    db: &mut PgConnection,
    email: &str,
    password_hash: &str,
    name: &str,
    country: &str,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        "INSERT INTO users (email, password_hash, display_name, country)
         VALUES ($1::text::citext, $2, $3, $4::text::char(2))
         ON CONFLICT (email) DO NOTHING RETURNING id",
        email,
        password_hash,
        name,
        country
    )
    .fetch_optional(db)
    .await
}

pub async fn by_email(pool: &PgPool, email: &str) -> sqlx::Result<Option<Credentials>> {
    sqlx::query_as!(
        Credentials,
        r#"SELECT id, email::text AS "email!", password_hash,
                  email_verified_at IS NOT NULL AS "verified!"
           FROM users
           WHERE email = $1::text::citext AND deleted_at IS NULL AND disabled_at IS NULL"#,
        email
    )
    .fetch_optional(pool)
    .await
}

pub async fn by_id(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<Credentials>> {
    sqlx::query_as!(
        Credentials,
        r#"SELECT id, email::text AS "email!", password_hash,
                  email_verified_at IS NOT NULL AS "verified!"
           FROM users WHERE id = $1 AND deleted_at IS NULL AND disabled_at IS NULL"#,
        id
    )
    .fetch_optional(pool)
    .await
}

pub async fn set_password(db: &mut PgConnection, id: Uuid, hash: &str) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE users SET password_hash = $2, updated_at = now() WHERE id = $1",
        id,
        hash
    )
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn mark_verified(db: &mut PgConnection, id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE users SET email_verified_at = COALESCE(email_verified_at, now()),
                updated_at = now() WHERE id = $1",
        id
    )
    .execute(db)
    .await
    .map(|_| ())
}

/// A new link cancels older links of the same kind.
pub async fn insert_one_time(
    db: &mut PgConnection,
    user_id: Uuid,
    purpose: Purpose,
    hash: &[u8],
    minutes: i32,
) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM one_time_tokens WHERE user_id = $1 AND purpose = $2",
        user_id,
        purpose.as_str()
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!(
        "INSERT INTO one_time_tokens (user_id, purpose, token_hash, expires_at)
         VALUES ($1, $2, $3, now() + make_interval(mins => $4))",
        user_id,
        purpose.as_str(),
        hash,
        minutes
    )
    .execute(db)
    .await
    .map(|_| ())
}

/// One statement, so a link cannot be used twice even at the same moment.
pub async fn use_one_time(
    db: &mut PgConnection,
    purpose: Purpose,
    hash: &[u8],
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar!(
        "UPDATE one_time_tokens t SET used_at = now() FROM users u
         WHERE t.token_hash = $1 AND t.purpose = $2 AND t.used_at IS NULL
           AND t.expires_at > now() AND u.id = t.user_id
           AND u.deleted_at IS NULL AND u.disabled_at IS NULL
         RETURNING t.user_id",
        hash,
        purpose.as_str()
    )
    .fetch_optional(db)
    .await
}

pub async fn insert_session(
    db: &mut PgConnection,
    user_id: Uuid,
    hash: &[u8],
    user_agent: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO sessions (user_id, token_hash, user_agent, idle_expires_at, expires_at)
         VALUES ($1, $2, $3, now() + interval '14 days', now() + interval '60 days')",
        user_id,
        hash,
        user_agent
    )
    .execute(db)
    .await
    .map(|_| ())
}

pub async fn find_session(pool: &PgPool, hash: &[u8]) -> sqlx::Result<Option<SessionUser>> {
    let found = sqlx::query!(
        r#"SELECT s.id, s.user_id, u.email_verified_at IS NOT NULL AS "verified!",
                  s.last_seen_at < now() - interval '5 minutes' AS "stale!"
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND s.kind = 'web' AND s.revoked_at IS NULL
             AND s.expires_at > now() AND s.idle_expires_at > now()
             AND u.deleted_at IS NULL AND u.disabled_at IS NULL"#,
        hash
    )
    .fetch_optional(pool)
    .await?;
    let Some(row) = found else { return Ok(None) };
    if row.stale {
        sqlx::query!(
            "UPDATE sessions SET last_seen_at = now(),
                    idle_expires_at = now() + interval '14 days' WHERE id = $1",
            row.id
        )
        .execute(pool)
        .await?;
    }
    Ok(Some(SessionUser {
        session_id: row.id,
        user_id: row.user_id,
        email_verified: row.verified,
    }))
}

pub async fn list_sessions(
    pool: &PgPool,
    user_id: Uuid,
    current: Uuid,
) -> sqlx::Result<Vec<SessionInfo>> {
    sqlx::query_as!(
        SessionInfo,
        r#"SELECT id, user_agent, created_at, last_seen_at, id = $2 AS "current!"
           FROM sessions
           WHERE user_id = $1 AND revoked_at IS NULL
             AND expires_at > now() AND idle_expires_at > now()
           ORDER BY last_seen_at DESC LIMIT 100"#,
        user_id,
        current
    )
    .fetch_all(pool)
    .await
}

pub async fn revoke_session(pool: &PgPool, user_id: Uuid, id: Uuid) -> sqlx::Result<bool> {
    let result = sqlx::query!(
        "UPDATE sessions SET revoked_at = now()
         WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL",
        id,
        user_id
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn revoke_all(
    db: &mut PgConnection,
    user_id: Uuid,
    except: Option<Uuid>,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE sessions SET revoked_at = now()
         WHERE user_id = $1 AND revoked_at IS NULL AND ($2::uuid IS NULL OR id <> $2)",
        user_id,
        except
    )
    .execute(db)
    .await
    .map(|_| ())
}
