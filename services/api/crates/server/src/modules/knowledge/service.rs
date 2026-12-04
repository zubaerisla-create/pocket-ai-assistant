//! A person's own memory and documents, searched before the internet.

use std::sync::Arc;

use ai::EmbeddingProvider;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::ApiError,
    modules::research::{Known, text},
};

pub const MAX_MEMORY_CHARS: usize = 500;
pub const MAX_DOCUMENT_CHARS: usize = 60_000;
const MAX_MEMORIES: i64 = 200;
const MAX_DOCUMENTS: i64 = 30;
const MAX_CHUNKS: i64 = 1500;
const EMBED_BATCH: usize = 16;

#[derive(Serialize, ToSchema)]
pub struct Memory {
    pub id: Uuid,
    pub text: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct DocumentInfo {
    pub id: Uuid,
    pub title: String,
    pub chars: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct Knowledge {
    pool: PgPool,
    embedder: Option<Arc<dyn EmbeddingProvider>>,
}

impl Knowledge {
    #[must_use]
    pub fn new(pool: PgPool, embedder: Option<Arc<dyn EmbeddingProvider>>) -> Self {
        Self { pool, embedder }
    }

    pub async fn memories(&self, user_id: Uuid) -> Result<Vec<Memory>, ApiError> {
        Ok(sqlx::query_as!(
            Memory,
            "SELECT id, text, created_at FROM memories WHERE user_id = $1
             ORDER BY created_at DESC",
            user_id
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn remember(&self, user_id: Uuid, text: &str) -> Result<Memory, ApiError> {
        let count = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM memories WHERE user_id = $1"#,
            user_id
        )
        .fetch_one(&self.pool)
        .await?;
        if count >= MAX_MEMORIES {
            return Err(ApiError::TooLarge);
        }
        let memory = sqlx::query_as!(
            Memory,
            "INSERT INTO memories (user_id, text) VALUES ($1, $2)
             RETURNING id, text, created_at",
            user_id,
            text
        )
        .fetch_one(&self.pool)
        .await?;
        self.embed_later(Target::Memory(memory.id), vec![memory.text.clone()]);
        Ok(memory)
    }

    /// Saves a fact unless the same one is there. True when it was new.
    pub async fn remember_once(&self, user_id: Uuid, text: &str) -> Result<bool, ApiError> {
        let known = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM memories
                              WHERE user_id = $1 AND lower(text) = lower($2)) AS "known!""#,
            user_id,
            text
        )
        .fetch_one(&self.pool)
        .await?;
        if known {
            return Ok(false);
        }
        self.remember(user_id, text).await.map(|_| true)
    }

    pub async fn forget(&self, user_id: Uuid, id: Uuid) -> Result<(), ApiError> {
        let done = sqlx::query!(
            "DELETE FROM memories WHERE id = $1 AND user_id = $2",
            id,
            user_id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(ApiError::NotFound);
        }
        Ok(())
    }

    pub async fn documents(&self, user_id: Uuid) -> Result<Vec<DocumentInfo>, ApiError> {
        Ok(sqlx::query_as!(
            DocumentInfo,
            "SELECT id, title, chars, created_at FROM documents WHERE user_id = $1
             ORDER BY created_at DESC",
            user_id
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn add_document(
        &self,
        user_id: Uuid,
        title: &str,
        body: &str,
    ) -> Result<DocumentInfo, ApiError> {
        let pieces = text::chunks(body);
        let mut tx = self.pool.begin().await?;
        // Locks the person's row, so two uploads cannot pass the limits together.
        sqlx::query!("SELECT id FROM users WHERE id = $1 FOR UPDATE", user_id)
            .fetch_one(&mut *tx)
            .await?;
        let (documents, chunks) = sqlx::query!(
            r#"SELECT (SELECT count(*) FROM documents WHERE user_id = $1) AS "documents!",
                      (SELECT count(*) FROM document_chunks WHERE user_id = $1) AS "chunks!""#,
            user_id
        )
        .fetch_one(&mut *tx)
        .await
        .map(|row| (row.documents, row.chunks))?;
        let new_chunks = i64::try_from(pieces.len()).unwrap_or(i64::MAX);
        if documents >= MAX_DOCUMENTS || chunks + new_chunks > MAX_CHUNKS {
            return Err(ApiError::TooLarge);
        }
        let info = sqlx::query_as!(
            DocumentInfo,
            "INSERT INTO documents (user_id, title, chars) VALUES ($1, $2, $3)
             RETURNING id, title, chars, created_at",
            user_id,
            title,
            i32::try_from(body.chars().count()).unwrap_or(i32::MAX)
        )
        .fetch_one(&mut *tx)
        .await?;
        let positions: Vec<i32> = (0..).take(pieces.len()).collect();
        let ids = sqlx::query_scalar!(
            "INSERT INTO document_chunks (document_id, user_id, position, text)
             SELECT $1, $2, * FROM unnest($3::int[], $4::text[])
             RETURNING id",
            info.id,
            user_id,
            &positions,
            &pieces
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        // Slow without a graphics card, so done after the reply. Word search works meanwhile.
        for (ids, texts) in ids.chunks(EMBED_BATCH).zip(pieces.chunks(EMBED_BATCH)) {
            self.embed_later(Target::Chunks(ids.to_vec()), texts.to_vec());
        }
        Ok(info)
    }

    pub async fn remove_document(&self, user_id: Uuid, id: Uuid) -> Result<(), ApiError> {
        let done = sqlx::query!(
            "DELETE FROM documents WHERE id = $1 AND user_id = $2",
            id,
            user_id
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(ApiError::NotFound);
        }
        Ok(())
    }

    pub async fn has_any(&self, user_id: Uuid) -> Result<bool, ApiError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM memories WHERE user_id = $1)
                   OR EXISTS (SELECT 1 FROM documents WHERE user_id = $1) AS "found!""#,
            user_id
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// Everything the person saved, for ranking against a question.
    pub async fn items(&self, user_id: Uuid) -> Result<Vec<Known>, ApiError> {
        let memories = sqlx::query!(
            "SELECT text, embedding FROM memories WHERE user_id = $1",
            user_id
        )
        .fetch_all(&self.pool)
        .await?;
        let chunks = sqlx::query!(
            "SELECT d.title, c.text, c.embedding FROM document_chunks c
             JOIN documents d ON d.id = c.document_id WHERE c.user_id = $1",
            user_id
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(memories
            .into_iter()
            .map(|row| Known::yours("Your memory".to_owned(), "memory", row.text, row.embedding))
            .chain(
                chunks
                    .into_iter()
                    .map(|row| Known::yours(row.title, "your document", row.text, row.embedding)),
            )
            .collect())
    }

    #[must_use]
    pub fn embedder(&self) -> Option<&Arc<dyn EmbeddingProvider>> {
        self.embedder.as_ref()
    }

    fn embed_later(&self, target: Target, texts: Vec<String>) {
        let Some(embedder) = self.embedder.clone() else {
            return;
        };
        let pool = self.pool.clone();
        tokio::spawn(async move {
            let vectors = match embedder.embed(&texts).await {
                Ok(vectors) => vectors,
                Err(error) => {
                    tracing::warn!(%error, "saved text could not be embedded");
                    return;
                }
            };
            let result = match target {
                Target::Memory(id) => {
                    sqlx::query!(
                        "UPDATE memories SET embedding = $2 WHERE id = $1",
                        id,
                        vectors.first().map(Vec::as_slice)
                    )
                    .execute(&pool)
                    .await
                }
                Target::Chunks(ids) => {
                    let mut result = Ok(Default::default());
                    for (id, vector) in ids.iter().zip(&vectors) {
                        result = sqlx::query!(
                            "UPDATE document_chunks SET embedding = $2 WHERE id = $1",
                            id,
                            vector.as_slice()
                        )
                        .execute(&pool)
                        .await;
                        if result.is_err() {
                            break;
                        }
                    }
                    result
                }
            };
            if let Err(error) = result {
                tracing::warn!(%error, "embedding could not be saved");
            }
        });
    }
}

enum Target {
    Memory(Uuid),
    Chunks(Vec<Uuid>),
}

const REMEMBER_STARTS: &[&str] = &[
    "remember that ",
    "remember: ",
    "remember ",
    "please remember ",
    "মনে রাখো যে ",
    "মনে রাখো ",
    "মনে রেখো ",
    "মনে রাখবে ",
    "mone rakho je ",
    "mone rakho ",
    "mone rekho ",
];
const REMEMBER_ENDS: &[&str] = &[
    " মনে রাখো",
    " মনে রেখো",
    " মনে রাখবে",
    " mone rakho",
    " mone rekho",
    " mone rakhba",
];

/// The fact in "remember that I like tea", or None for other messages.
#[must_use]
pub fn remember_request(message: &str) -> Option<String> {
    let message = message.trim().trim_end_matches(['.', '!', '।']);
    let lower = message.to_ascii_lowercase();
    let fact = REMEMBER_STARTS
        .iter()
        .find(|start| lower.starts_with(*start))
        .and_then(|start| message.get(start.len()..))
        .or_else(|| {
            REMEMBER_ENDS
                .iter()
                .find(|end| lower.ends_with(*end))
                .and_then(|end| message.get(..message.len() - end.len()))
        })?
        .trim();
    let length = fact.chars().count();
    (3..=MAX_MEMORY_CHARS)
        .contains(&length)
        .then(|| fact.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_to_remember() {
        assert_eq!(
            remember_request("Remember that I like tea."),
            Some("I like tea".into())
        );
        assert_eq!(
            remember_request("আমার জন্মদিন ৫ মে মনে রাখো।"),
            Some("আমার জন্মদিন ৫ মে".into())
        );
        assert_eq!(
            remember_request("mone rakho amar bike lal"),
            Some("amar bike lal".into())
        );
        assert_eq!(remember_request("Do you remember me?"), None);
        assert_eq!(remember_request("remember x"), None);
    }
}
