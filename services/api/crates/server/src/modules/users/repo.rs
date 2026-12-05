use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::modules::conversations;

#[derive(Serialize, ToSchema)]
pub struct Me {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub country: String,
    pub email_verified: bool,
    pub is_admin: bool,
    pub created_at: DateTime<Utc>,
}

/// `admin_email` decides who is the admin: see `WebSettings::is_admin`.
pub async fn find(pool: &PgPool, id: Uuid, admin_email: &str) -> sqlx::Result<Option<Me>> {
    sqlx::query_as!(
        Me,
        r#"SELECT id, email::text AS "email!", display_name, country::text AS "country!",
                  email_verified_at IS NOT NULL AS "email_verified!",
                  (email = $2::text::citext AND email_verified_at IS NOT NULL) AS "is_admin!",
                  created_at
           FROM users WHERE id = $1 AND deleted_at IS NULL"#,
        id,
        admin_email
    )
    .fetch_optional(pool)
    .await
}

pub async fn rename(pool: &PgPool, id: Uuid, name: &str) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE users SET display_name = $2, updated_at = now() WHERE id = $1",
        id,
        name
    )
    .execute(pool)
    .await
    .map(|_| ())
}

/// Frees the email and removes personal details at once.
pub async fn delete(pool: &PgPool, id: Uuid) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    conversations::service::erase_all(&mut tx, id).await?;
    sqlx::query!(
        "UPDATE users SET deleted_at = now(), updated_at = now(),
                email = ('deleted-' || id || '@invalid')::citext,
                display_name = 'Deleted', password_hash = 'deleted'
         WHERE id = $1",
        id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!("DELETE FROM sessions WHERE user_id = $1", id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM one_time_tokens WHERE user_id = $1", id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
