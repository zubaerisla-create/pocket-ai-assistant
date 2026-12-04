use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{error::ApiError, modules::research::Activity};

const TITLE_CHARS: usize = 60;

#[derive(Serialize, ToSchema)]
pub struct Conversation {
    pub id: Uuid,
    pub title: String,
    pub last_message_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct MessageView {
    pub id: Uuid,
    /// "user" or "assistant".
    pub role: String,
    pub text: String,
    /// "running", "complete", "cancelled", "failed" or "interrupted".
    pub status: String,
    /// Set while the answer is being written.
    pub generation_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    /// What the assistant did for this answer, and its sources.
    #[schema(value_type = Option<Activity>)]
    pub activity: Option<sqlx::types::Json<Activity>>,
    /// The person's rating of an answer: 1 good, -1 bad.
    pub rating: Option<i16>,
}

/// One message on the path from the start of the chat.
pub struct PathMessage {
    pub role: String,
    pub text: String,
    pub model_id: Option<Uuid>,
    pub provider_state: Option<Value>,
}

pub fn parts(text: &str) -> Value {
    json!([{"type": "text", "text": text}])
}

pub async fn create(pool: &PgPool, user_id: Uuid) -> Result<Conversation, ApiError> {
    create_for(pool, user_id, false).await
}

/// `via_api`: made through a key; not listed in the app.
pub async fn create_for(
    pool: &PgPool,
    user_id: Uuid,
    via_api: bool,
) -> Result<Conversation, ApiError> {
    Ok(sqlx::query_as!(
        Conversation,
        "INSERT INTO conversations (user_id, via_api) VALUES ($1, $2)
         RETURNING id, title, last_message_at",
        user_id,
        via_api
    )
    .fetch_one(pool)
    .await?)
}

pub async fn list(
    pool: &PgPool,
    user_id: Uuid,
    after: Option<(DateTime<Utc>, Uuid)>,
    limit: i64,
) -> Result<Vec<Conversation>, ApiError> {
    let (time, id) = after.unzip();
    Ok(sqlx::query_as!(
        Conversation,
        "SELECT id, title, last_message_at FROM conversations
         WHERE user_id = $1 AND deleted_at IS NULL AND archived_at IS NULL
           AND active_leaf_id IS NOT NULL AND NOT via_api
           AND ($2::timestamptz IS NULL OR (last_message_at, id) < ($2, $3::uuid))
         ORDER BY last_message_at DESC, id DESC LIMIT $4",
        user_id,
        time,
        id,
        limit
    )
    .fetch_all(pool)
    .await?)
}

pub async fn find(pool: &PgPool, user_id: Uuid, id: Uuid) -> Result<Conversation, ApiError> {
    sqlx::query_as!(
        Conversation,
        "SELECT id, title, last_message_at FROM conversations
         WHERE id = $1 AND user_id = $2 AND deleted_at IS NULL",
        id,
        user_id
    )
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::NotFound)
}

pub async fn messages(
    pool: &PgPool,
    user_id: Uuid,
    id: Uuid,
) -> Result<Vec<MessageView>, ApiError> {
    find(pool, user_id, id).await?;
    Ok(sqlx::query_as!(
        MessageView,
        r#"WITH RECURSIVE path AS (
               SELECT m.*, 0 AS depth FROM messages m
               JOIN conversations c ON c.id = m.conversation_id AND c.active_leaf_id = m.id
               WHERE c.id = $1
               UNION ALL
               SELECT m.*, path.depth + 1 FROM messages m
               JOIN path ON m.id = path.parent_id
           )
           SELECT path.id AS "id!", role AS "role!", search_text AS "text!",
                  path.status AS "status!", g.id AS "generation_id?",
                  path.created_at AS "created_at!",
                  path.activity AS "activity: sqlx::types::Json<Activity>",
                  r.rating AS "rating?"
           FROM path
           LEFT JOIN generations g ON g.assistant_message_id = path.id AND g.status = 'running'
           LEFT JOIN answer_ratings r ON r.message_id = path.id
           WHERE path.deleted_at IS NULL
           ORDER BY depth DESC"#,
        id
    )
    .fetch_all(pool)
    .await?)
}

/// Locks the conversation and returns its newest message on screen.
pub async fn lock(
    db: &mut PgConnection,
    user_id: Uuid,
    id: Uuid,
) -> Result<Option<Uuid>, ApiError> {
    sqlx::query_scalar!(
        "SELECT active_leaf_id FROM conversations
         WHERE id = $1 AND user_id = $2 AND deleted_at IS NULL FOR UPDATE",
        id,
        user_id
    )
    .fetch_optional(db)
    .await?
    .ok_or(ApiError::NotFound)
}

pub async fn path_to(
    db: &mut PgConnection,
    conversation_id: Uuid,
    leaf: Uuid,
) -> Result<Vec<PathMessage>, ApiError> {
    Ok(sqlx::query_as!(
        PathMessage,
        r#"WITH RECURSIVE path AS (
               SELECT m.*, 0 AS depth FROM messages m
               WHERE m.id = $1 AND m.conversation_id = $2
               UNION ALL
               SELECT m.*, path.depth + 1 FROM messages m JOIN path ON m.id = path.parent_id
           )
           SELECT role AS "role!", search_text AS "text!", model_id, provider_state
           FROM path WHERE deleted_at IS NULL AND search_text <> ''
           ORDER BY depth DESC"#,
        leaf,
        conversation_id
    )
    .fetch_all(db)
    .await?)
}

pub struct NewTurn {
    pub user_message_id: Uuid,
    pub assistant_message_id: Uuid,
}

/// Adds the question and an empty answer, and shows them.
pub async fn add_turn(
    db: &mut PgConnection,
    conversation_id: Uuid,
    parent: Option<Uuid>,
    text: &str,
    model_id: Uuid,
) -> Result<NewTurn, ApiError> {
    let user_message_id = sqlx::query_scalar!(
        "INSERT INTO messages (conversation_id, parent_id, role, parts, search_text, status)
         VALUES ($1, $2, 'user', $3, $4, 'complete') RETURNING id",
        conversation_id,
        parent,
        parts(text),
        text
    )
    .fetch_one(&mut *db)
    .await?;
    let assistant_message_id = sqlx::query_scalar!(
        "INSERT INTO messages (conversation_id, parent_id, role, parts, status, model_id)
         VALUES ($1, $2, 'assistant', $3, 'running', $4) RETURNING id",
        conversation_id,
        user_message_id,
        parts(""),
        model_id
    )
    .fetch_one(&mut *db)
    .await?;
    let title: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = title.chars().take(TITLE_CHARS).collect();
    sqlx::query!(
        "UPDATE conversations SET active_leaf_id = $2, last_message_at = now(),
                title = CASE WHEN title = '' THEN $3 ELSE title END
         WHERE id = $1",
        conversation_id,
        assistant_message_id,
        title
    )
    .execute(db)
    .await?;
    Ok(NewTurn {
        user_message_id,
        assistant_message_id,
    })
}

/// Does nothing when the message was erased meanwhile.
pub async fn save_answer(
    db: &mut PgConnection,
    id: Uuid,
    text: &str,
    status: &str,
    provider_state: Option<&Value>,
) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE messages SET parts = $2, search_text = $3, status = $4, provider_state = $5
         WHERE id = $1",
        id,
        parts(text),
        text,
        status,
        provider_state
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn save_activity(
    db: &mut PgConnection,
    id: Uuid,
    activity: &Activity,
) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE messages SET activity = $2 WHERE id = $1",
        id,
        sqlx::types::Json(activity) as _
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Keeps the text saved so far.
pub async fn mark_interrupted(db: &mut PgConnection, id: Uuid) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE messages SET status = 'interrupted' WHERE id = $1 AND status = 'running'",
        id
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Called when an account is deleted.
pub async fn erase_all(db: &mut PgConnection, user_id: Uuid) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE conversations SET active_leaf_id = NULL WHERE user_id = $1",
        user_id
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!("DELETE FROM conversations WHERE user_id = $1", user_id)
        .execute(db)
        .await
        .map(|_| ())
}
