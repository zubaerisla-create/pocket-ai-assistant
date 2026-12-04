//! What the assistant learns from conversations. Facts a person tells about
//! themselves are kept in their own memory. Answers researched on the internet
//! are kept for everyone, reused for the same question, and given as evidence
//! for similar ones. A thumbs down stops an answer from being reused.

pub mod handlers;

use std::{collections::HashSet, sync::Arc, time::Duration};

use ai::EmbeddingProvider;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{PgPool, types::Json};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::ApiError,
    modules::research::{
        Known, SourceRef,
        router::{Language, Plan},
        text,
    },
};

/// Answers about now are kept for a few hours, others for two months.
const FRESH_HOURS: i32 = 6;
const KEEP_DAYS: i32 = 60;
const CANDIDATES: i64 = 300;
/// Word overlap for the same question asked again, and for a related one.
const SAME_WORDS: f32 = 0.8;
const RELATED_WORDS: f32 = 0.45;
/// The same, by meaning, when an embedding model runs.
const SAME_MEANING: f32 = 0.93;
const RELATED_MEANING: f32 = 0.8;
const EMBED_TIME: Duration = Duration::from_secs(8);
/// Room for a related answer in the evidence.
const RELATED_CHARS: usize = 1500;
const MIN_ANSWER_CHARS: usize = 40;

/// An answer learned earlier that fits a new question.
pub struct Recall {
    pub id: Uuid,
    pub question: String,
    pub answer: String,
    pub sources: Vec<SourceRef>,
    /// The same question in the same language: the answer can be given again.
    pub same: bool,
}

impl Recall {
    /// As evidence for a related question.
    #[must_use]
    pub fn as_known(&self) -> Known {
        Known {
            label: format!("Earlier research: {}", text::shorten(&self.question, 80)),
            site: "earlier research".to_owned(),
            yours: false,
            text: text::shorten(&self.answer, RELATED_CHARS),
            embedding: None,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LearnedAnswer {
    pub id: Uuid,
    pub question: String,
    pub answer: String,
    #[schema(value_type = Vec<SourceRef>)]
    pub sources: Json<Vec<SourceRef>>,
    pub language: String,
    pub uses: i32,
    pub good: i32,
    pub bad: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct Learning {
    pool: PgPool,
    embedder: Option<Arc<dyn EmbeddingProvider>>,
}

pub fn language_code(language: Language) -> &'static str {
    match language {
        Language::Bangla => "bangla",
        Language::Banglish => "banglish",
        Language::English => "english",
    }
}

impl Learning {
    #[must_use]
    pub fn new(pool: PgPool, embedder: Option<Arc<dyn EmbeddingProvider>>) -> Self {
        Self { pool, embedder }
    }

    /// The best earlier answer for a question, if one is close enough.
    pub async fn recall(&self, question: &str, plan: Plan) -> Result<Option<Recall>, ApiError> {
        let rows = sqlx::query!(
            r#"SELECT id, question, answer, language, embedding,
                      sources AS "sources: Json<Vec<SourceRef>>"
               FROM learned_answers
               WHERE bad <= good AND ($1 = false OR needs_fresh)
                 AND created_at > now() - CASE WHEN needs_fresh
                     THEN make_interval(hours => $2) ELSE make_interval(days => $3) END
               ORDER BY created_at DESC LIMIT $4"#,
            plan.needs_fresh,
            FRESH_HOURS,
            KEEP_DAYS,
            CANDIDATES
        )
        .fetch_all(&self.pool)
        .await?;
        if rows.is_empty() {
            return Ok(None);
        }
        let asked = word_set(question);
        let vector = self.embed(question).await;
        let mut best: Option<(f32, f32, usize)> = None;
        for (index, row) in rows.iter().enumerate() {
            let words = overlap(&asked, &word_set(&row.question));
            let meaning = match (&vector, &row.embedding) {
                (Some(a), Some(b)) => cosine(a, b),
                _ => 0.0,
            };
            let score = words.max(meaning);
            if best.is_none_or(|(old, _, _)| score > old) {
                best = Some((score, meaning, index));
            }
        }
        let Some((_, meaning, index)) = best else {
            return Ok(None);
        };
        let row = &rows[index];
        let words = overlap(&asked, &word_set(&row.question));
        let related = words >= RELATED_WORDS || meaning >= RELATED_MEANING;
        if !related {
            return Ok(None);
        }
        let same = (words >= SAME_WORDS || meaning >= SAME_MEANING)
            && row.language == language_code(plan.language);
        Ok(Some(Recall {
            id: row.id,
            question: row.question.clone(),
            answer: row.answer.clone(),
            sources: row.sources.0.clone(),
            same,
        }))
    }

    /// Keeps a researched answer for everyone.
    pub async fn keep(
        &self,
        message_id: Uuid,
        question: &str,
        answer: &str,
        sources: &[SourceRef],
        plan: Plan,
    ) -> Result<(), ApiError> {
        if answer.trim().chars().count() < MIN_ANSWER_CHARS
            || sources.is_empty()
            || sources.iter().any(|source| source.quality == "yours")
        {
            return Ok(());
        }
        let id = sqlx::query_scalar!(
            "INSERT INTO learned_answers (message_id, question, answer, sources, language,
                 needs_fresh)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (message_id) DO NOTHING RETURNING id",
            message_id,
            question,
            answer,
            Json(sources) as _,
            language_code(plan.language),
            plan.needs_fresh
        )
        .fetch_optional(&self.pool)
        .await?;
        if let (Some(id), Some(vector)) = (id, self.embed(question).await) {
            sqlx::query!(
                "UPDATE learned_answers SET embedding = $2 WHERE id = $1",
                id,
                &vector
            )
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// Notes that an answer was given again, so its ratings count.
    pub async fn used(&self, message_id: Uuid, learned_id: Uuid) -> Result<(), ApiError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "INSERT INTO learned_uses (message_id, learned_id) VALUES ($1, $2)
             ON CONFLICT DO NOTHING",
            message_id,
            learned_id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE learned_answers SET uses = uses + 1 WHERE id = $1",
            learned_id
        )
        .execute(&mut *tx)
        .await?;
        Ok(tx.commit().await?)
    }

    /// 1 good, -1 bad, 0 removes the rating.
    pub async fn rate(&self, user_id: Uuid, message_id: Uuid, rating: i16) -> Result<(), ApiError> {
        let mut tx = self.pool.begin().await?;
        let mine = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM messages m JOIN conversations c ON c.id = m.conversation_id
                   WHERE m.id = $1 AND c.user_id = $2 AND m.role = 'assistant'
                     AND m.deleted_at IS NULL AND c.deleted_at IS NULL
               ) AS "mine!""#,
            message_id,
            user_id
        )
        .fetch_one(&mut *tx)
        .await?;
        if !mine {
            return Err(ApiError::NotFound);
        }
        if rating == 0 {
            sqlx::query!(
                "DELETE FROM answer_ratings WHERE message_id = $1",
                message_id
            )
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query!(
                "INSERT INTO answer_ratings (message_id, user_id, rating) VALUES ($1, $2, $3)
                 ON CONFLICT (message_id) DO UPDATE SET rating = $3, created_at = now()",
                message_id,
                user_id,
                rating
            )
            .execute(&mut *tx)
            .await?;
        }
        // Counts every rating of the learned answer: where it was first given and reused.
        sqlx::query!(
            "WITH linked AS (
                 SELECT id FROM learned_answers WHERE message_id = $1
                 UNION SELECT learned_id FROM learned_uses WHERE message_id = $1
             ), rated AS (
                 SELECT l.id, r.rating FROM learned_answers l
                 JOIN answer_ratings r ON r.message_id = l.message_id
                 WHERE l.id IN (SELECT id FROM linked)
                 UNION ALL
                 SELECT u.learned_id, r.rating FROM learned_uses u
                 JOIN answer_ratings r ON r.message_id = u.message_id
                 WHERE u.learned_id IN (SELECT id FROM linked)
             )
             UPDATE learned_answers l
             SET good = (SELECT count(*) FROM rated WHERE rated.id = l.id AND rating = 1),
                 bad = (SELECT count(*) FROM rated WHERE rated.id = l.id AND rating = -1)
             WHERE l.id IN (SELECT id FROM linked)",
            message_id
        )
        .execute(&mut *tx)
        .await?;
        Ok(tx.commit().await?)
    }

    pub async fn list(&self) -> Result<Vec<LearnedAnswer>, ApiError> {
        Ok(sqlx::query_as!(
            LearnedAnswer,
            r#"SELECT id, question, answer, language, uses, good, bad, created_at,
                      sources AS "sources: Json<Vec<SourceRef>>"
               FROM learned_answers ORDER BY created_at DESC LIMIT 200"#
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn count(&self) -> Result<i64, ApiError> {
        Ok(
            sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM learned_answers"#)
                .fetch_one(&self.pool)
                .await?,
        )
    }

    pub async fn forget(&self, id: Uuid) -> Result<(), ApiError> {
        let done = sqlx::query!("DELETE FROM learned_answers WHERE id = $1", id)
            .execute(&self.pool)
            .await?;
        if done.rows_affected() == 0 {
            return Err(ApiError::NotFound);
        }
        Ok(())
    }

    async fn embed(&self, text: &str) -> Option<Vec<f32>> {
        let embedder = self.embedder.as_ref()?;
        let texts = [text.to_owned()];
        match tokio::time::timeout(EMBED_TIME, embedder.embed(&texts)).await {
            Ok(Ok(mut vectors)) if !vectors.is_empty() => Some(vectors.swap_remove(0)),
            Ok(Ok(_)) => None,
            Ok(Err(error)) => {
                tracing::warn!(%error, "question could not be embedded");
                None
            }
            Err(_) => {
                tracing::warn!("embedding the question was too slow");
                None
            }
        }
    }
}

fn word_set(text: &str) -> HashSet<String> {
    text::words(text).into_iter().collect()
}

/// Shared words over all words: 1 for the same words.
fn overlap(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    let all = a.union(b).count();
    if all == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)] // Word counts are small.
    let ratio = a.intersection(b).count() as f32 / all as f32;
    ratio
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let size = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let sizes = size(a) * size(b);
    if sizes == 0.0 { 0.0 } else { dot / sizes }
}

/// Words that make a sentence a question, not a statement.
const QUESTION_WORDS: &[&str] = &[
    "what",
    "who",
    "where",
    "when",
    "why",
    "how",
    "which",
    "ki",
    "keno",
    "kivabe",
    "kothay",
    "koto",
    "kobe",
    "kon",
    "ke",
    "কী",
    "কি",
    "কেন",
    "কীভাবে",
    "কোথায়",
    "কত",
    "কবে",
    "কোন",
    "কে",
];

/// Starts of sentences in which people tell something lasting about themselves.
const ABOUT_ME_STARTS: &[&str] = &[
    "my name is ",
    "i live in ",
    "i am from ",
    "i'm from ",
    "i work at ",
    "i work as ",
    "i work in ",
    "i study ",
    "i was born ",
    "my birthday is ",
    "my wife",
    "my husband",
    "my son",
    "my daughter",
    "my father",
    "my mother",
    "my brother",
    "my sister",
    "my job ",
    "my profession ",
    "my favorite ",
    "my favourite ",
    "amar nam ",
    "amar bari ",
    "amar basa ",
    "amar jonmodin ",
    "amar bou",
    "amar wife",
    "amar baba",
    "amar abbu",
    "amar ammu",
    "amar bhai",
    "amar bon",
    "amar pesha ",
    "amar priyo ",
    "আমার নাম ",
    "আমার বাড়ি ",
    "আমার বাসা ",
    "আমার জন্মদিন ",
    "আমার স্ত্রী",
    "আমার স্বামী",
    "আমার বাবা",
    "আমার মা ",
    "আমার আব্বু",
    "আমার আম্মু",
    "আমার ভাই",
    "আমার বোন",
    "আমার পেশা ",
    "আমার প্রিয় ",
];

/// Ends of such sentences, as in "ami Dhakay thaki".
const ABOUT_ME_ENDS: &[&str] = &[
    " thaki",
    " kaj kori",
    " pori",
    " porashona kori",
    " থাকি",
    " কাজ করি",
    " পড়ি",
    " পড়াশোনা করি",
];

/// Lasting facts a person states about themselves, such as "My name is Rafi".
#[must_use]
pub fn about_person(message: &str) -> Vec<String> {
    let mut facts = Vec::new();
    let mut sentence = String::new();
    for c in message.chars().chain(['\n']) {
        if matches!(c, '.' | '!' | '?' | '।' | '\n') {
            let candidate = sentence.trim().to_owned();
            sentence.clear();
            if c != '?' && is_about_me(&candidate) {
                facts.push(candidate);
            }
        } else {
            sentence.push(c);
        }
    }
    facts
}

fn is_about_me(sentence: &str) -> bool {
    let lower = sentence.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .collect();
    let length = sentence.chars().count();
    if words.len() < 3 || words.len() > 20 || !(8..=200).contains(&length) {
        return false;
    }
    if words.iter().any(|word| QUESTION_WORDS.contains(word)) || lower.contains("remember") {
        return false;
    }
    let starts_with_me = lower.starts_with("ami ") || lower.starts_with("আমি ");
    ABOUT_ME_STARTS.iter().any(|start| lower.starts_with(start))
        || (starts_with_me && ABOUT_ME_ENDS.iter().any(|end| lower.ends_with(end)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_lasting_facts_only() {
        assert_eq!(
            about_person("Hi! My name is Rafi. Can you help me with Python?"),
            ["My name is Rafi"]
        );
        assert_eq!(
            about_person("ami Dhakay thaki. ajke weather kemon"),
            ["ami Dhakay thaki"]
        );
        assert_eq!(about_person("আমার নাম জুবায়ের।"), ["আমার নাম জুবায়ের"]);
        assert!(about_person("What is my name?").is_empty());
        assert!(about_person("amar nam ki").is_empty());
        assert!(about_person("Remember that my name is Rafi").is_empty());
        assert!(about_person("Write a poem about rain").is_empty());
    }

    #[test]
    fn similar_questions_share_words() {
        let a = word_set("What is the capital of Bangladesh?");
        let b = word_set("what is the capital of bangladesh");
        let c = word_set("How tall is Mount Everest?");
        assert!(overlap(&a, &b) >= SAME_WORDS);
        assert!(overlap(&a, &c) < RELATED_WORDS);
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
    }
}
