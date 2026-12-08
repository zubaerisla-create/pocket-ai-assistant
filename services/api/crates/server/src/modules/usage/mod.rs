//! Spending limits. Money and tokens are reserved before a call and settled after it.

pub mod handlers;

use ai::Usage;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{config::Budget, error::ApiError};

#[derive(Clone)]
pub struct UsageService {
    pool: PgPool,
    budget: Budget,
}

pub struct Charge {
    pub usage: Usage,
    pub cost_micros: i64,
    pub is_estimated: bool,
    /// The answer failed before saying anything: it does not count as a request.
    pub refund_request: bool,
}

impl Charge {
    #[must_use]
    pub fn tokens(&self) -> i64 {
        let total = self.usage.input_tokens + self.usage.output_tokens;
        i64::try_from(total).unwrap_or(i64::MAX)
    }
}

/// What the finished generation had reserved.
pub struct Reservation<'a> {
    pub user_id: Uuid,
    pub provider_code: &'a str,
    pub model_id: Uuid,
    pub generation_id: Uuid,
    pub reserved_micros: i64,
    pub reserved_tokens: i64,
    pub started_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct MyUsage {
    /// 0 to 100, the largest of money, request and token use.
    pub day_percent: i64,
    pub month_percent: i64,
    pub requests_today: i32,
    pub requests_per_day: i32,
    pub tokens_today: i64,
    pub tokens_per_day: i64,
    pub tokens_this_month: i64,
    /// When the daily limits start again: midnight UTC.
    pub resets_at: DateTime<Utc>,
}

struct Limit {
    scope: String,
    kind: &'static str,
    start: NaiveDate,
    micros: Option<i64>,
    requests: Option<i32>,
    tokens: Option<i64>,
    error: ApiError,
}

fn month(day: NaiveDate) -> NaiveDate {
    day.with_day(1).unwrap_or(day)
}

impl UsageService {
    #[must_use]
    pub fn new(pool: PgPool, budget: Budget) -> Self {
        Self { pool, budget }
    }

    /// All limits pass, or the caller's transaction must be rolled back.
    /// Rows are taken in a fixed order, so two requests cannot block each other.
    pub async fn reserve(
        &self,
        db: &mut PgConnection,
        user_id: Uuid,
        provider_code: &str,
        micros: i64,
        tokens: i64,
        now: DateTime<Utc>,
    ) -> Result<(), ApiError> {
        let limits = self.limits(db, user_id, provider_code, now).await?;
        self.reserve_limits(db, &limits, micros, tokens).await
    }

    /// Checks provider and site spending limits for a guest chat call.
    pub async fn reserve_guest(
        &self,
        db: &mut PgConnection,
        provider_code: &str,
        micros: i64,
        tokens: i64,
        now: DateTime<Utc>,
    ) -> Result<(), ApiError> {
        let limits = self.guest_limits(db, provider_code, now).await?;
        self.reserve_limits(db, &limits, micros, tokens).await
    }

    async fn reserve_limits(
        &self,
        db: &mut PgConnection,
        limits: &[Limit],
        micros: i64,
        tokens: i64,
    ) -> Result<(), ApiError> {
        for limit in limits {
            let done = sqlx::query!(
                "INSERT INTO spend_periods AS s
                     (scope, period_kind, period_start, reserved_micros, request_count,
                      reserved_tokens)
                 SELECT $1, $2, $3, $4, 1, $7
                 WHERE ($5::bigint IS NULL OR $4 <= $5) AND ($6::int IS NULL OR 1 <= $6)
                   AND ($8::bigint IS NULL OR $7 <= $8)
                 ON CONFLICT (scope, period_kind, period_start) DO UPDATE
                 SET reserved_micros = s.reserved_micros + $4,
                     request_count = s.request_count + 1,
                     reserved_tokens = s.reserved_tokens + $7
                 WHERE ($5::bigint IS NULL OR s.reserved_micros + s.spent_micros + $4 <= $5)
                   AND ($6::int IS NULL OR s.request_count + 1 <= $6)
                   AND ($8::bigint IS NULL OR s.reserved_tokens + s.used_tokens + $7 <= $8)",
                limit.scope,
                limit.kind,
                limit.start,
                micros,
                limit.micros,
                limit.requests,
                tokens,
                limit.tokens
            )
            .execute(&mut *db)
            .await?;
            if done.rows_affected() == 0 {
                if limit.error == ApiError::AiOff {
                    tracing::warn!(scope = limit.scope, "AI spending limit reached");
                }
                return Err(limit.error.clone());
            }
        }
        Ok(())
    }

    async fn guest_limits(
        &self,
        db: &mut PgConnection,
        provider_code: &str,
        now: DateTime<Utc>,
    ) -> Result<Vec<Limit>, ApiError> {
        let row = sqlx::query!(
            r#"SELECT daily_limit_micros AS "provider_day?",
                      monthly_limit_micros AS "provider_month?"
               FROM ai_providers WHERE code = $1"#,
            provider_code
        )
        .fetch_one(db)
        .await?;
        let day = now.date_naive();
        let pair = |scope: String, by_day, by_month| {
            [
                Limit {
                    scope: scope.clone(),
                    kind: "day",
                    start: day,
                    micros: by_day,
                    requests: None,
                    tokens: None,
                    error: ApiError::AiOff,
                },
                Limit {
                    scope,
                    kind: "month",
                    start: month(day),
                    micros: by_month,
                    requests: None,
                    tokens: None,
                    error: ApiError::AiOff,
                },
            ]
        };
        let mut limits = Vec::new();
        limits.extend(pair(
            format!("provider:{provider_code}"),
            row.provider_day,
            row.provider_month,
        ));
        limits.extend(pair(
            "site".to_owned(),
            Some(self.budget.daily_micros),
            Some(self.budget.monthly_micros),
        ));
        Ok(limits)
    }

    async fn limits(
        &self,
        db: &mut PgConnection,
        user_id: Uuid,
        provider_code: &str,
        now: DateTime<Utc>,
    ) -> Result<Vec<Limit>, ApiError> {
        let row = sqlx::query!(
            r#"SELECT l.daily_limit_micros AS user_day, l.monthly_limit_micros AS user_month,
                      COALESCE(u.daily_request_limit, l.daily_request_limit) AS "requests!",
                      COALESCE(u.daily_token_limit, l.daily_token_limit) AS "tokens!",
                      p.daily_limit_micros AS "provider_day?",
                      p.monthly_limit_micros AS "provider_month?"
               FROM users u JOIN plans l ON l.code = u.plan_code
               CROSS JOIN ai_providers p WHERE u.id = $1 AND p.code = $2"#,
            user_id,
            provider_code
        )
        .fetch_one(db)
        .await?;
        let day = now.date_naive();
        let pair = |scope: String, by_day, by_month, requests, tokens, error: ApiError| {
            [
                Limit {
                    scope: scope.clone(),
                    kind: "day",
                    start: day,
                    micros: by_day,
                    requests,
                    tokens,
                    error: error.clone(),
                },
                Limit {
                    scope,
                    kind: "month",
                    start: month(day),
                    micros: by_month,
                    requests: None,
                    tokens: None,
                    error,
                },
            ]
        };
        let off = ApiError::AiOff;
        let mut limits = Vec::new();
        limits.extend(pair(
            format!("user:{user_id}"),
            Some(row.user_day),
            Some(row.user_month),
            Some(row.requests),
            Some(row.tokens),
            ApiError::QuotaExceeded,
        ));
        limits.extend(pair(
            format!("provider:{provider_code}"),
            row.provider_day,
            row.provider_month,
            None,
            None,
            off.clone(),
        ));
        limits.extend(pair(
            "site".to_owned(),
            Some(self.budget.daily_micros),
            Some(self.budget.monthly_micros),
            None,
            None,
            off,
        ));
        Ok(limits)
    }

    pub async fn settle(
        &self,
        db: &mut PgConnection,
        held: &Reservation<'_>,
        charge: &Charge,
    ) -> Result<(), ApiError> {
        let count = |tokens: u64| i64::try_from(tokens).unwrap_or(i64::MAX);
        sqlx::query!(
            "INSERT INTO usage_records (user_id, generation_id, model_id, input_tokens,
                 cached_tokens, output_tokens, reasoning_tokens, cost_micros, is_estimated)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            held.user_id,
            held.generation_id,
            held.model_id,
            count(charge.usage.input_tokens),
            count(charge.usage.cached_tokens),
            count(charge.usage.output_tokens),
            count(charge.usage.reasoning_tokens),
            charge.cost_micros,
            charge.is_estimated
        )
        .execute(&mut *db)
        .await?;
        let day = held.started_at.date_naive();
        let scopes = [
            format!("user:{}", held.user_id),
            format!("provider:{}", held.provider_code),
            "site".to_owned(),
        ];
        // Same order as reserve.
        self.settle_scopes(
            db,
            &scopes,
            day,
            held.reserved_micros,
            held.reserved_tokens,
            charge,
        )
        .await
    }

    pub async fn settle_guest(
        &self,
        db: &mut PgConnection,
        provider_code: &str,
        reserved_micros: i64,
        reserved_tokens: i64,
        started_at: DateTime<Utc>,
        charge: &Charge,
    ) -> Result<(), ApiError> {
        let day = started_at.date_naive();
        let scopes = [format!("provider:{provider_code}"), "site".to_owned()];
        self.settle_scopes(db, &scopes, day, reserved_micros, reserved_tokens, charge)
            .await
    }

    async fn settle_scopes(
        &self,
        db: &mut PgConnection,
        scopes: &[String],
        day: NaiveDate,
        reserved_micros: i64,
        reserved_tokens: i64,
        charge: &Charge,
    ) -> Result<(), ApiError> {
        for scope in scopes {
            for (kind, start) in [("day", day), ("month", month(day))] {
                sqlx::query!(
                    "UPDATE spend_periods SET reserved_micros = GREATEST(reserved_micros - $4, 0),
                            spent_micros = spent_micros + $5,
                            reserved_tokens = GREATEST(reserved_tokens - $6, 0),
                            used_tokens = used_tokens + $7,
                            request_count = request_count - CASE WHEN $8 THEN 1 ELSE 0 END
                     WHERE scope = $1 AND period_kind = $2 AND period_start = $3",
                    scope,
                    kind,
                    start,
                    reserved_micros,
                    charge.cost_micros,
                    reserved_tokens,
                    charge.tokens(),
                    charge.refund_request
                )
                .execute(&mut *db)
                .await?;
            }
        }
        Ok(())
    }

    pub async fn mine(&self, user_id: Uuid, now: DateTime<Utc>) -> Result<MyUsage, ApiError> {
        let day = now.date_naive();
        let row = sqlx::query!(
            r#"SELECT l.daily_limit_micros AS day_limit, l.monthly_limit_micros AS month_limit,
                      COALESCE(u.daily_request_limit, l.daily_request_limit) AS "request_limit!",
                      COALESCE(u.daily_token_limit, l.daily_token_limit) AS "token_limit!",
                      COALESCE(d.reserved_micros + d.spent_micros, 0) AS "day!",
                      COALESCE(m.reserved_micros + m.spent_micros, 0) AS "month!",
                      COALESCE(d.request_count, 0) AS "requests!",
                      COALESCE(d.reserved_tokens + d.used_tokens, 0) AS "tokens!",
                      COALESCE(m.used_tokens, 0) AS "month_tokens!"
               FROM users u JOIN plans l ON l.code = u.plan_code
               LEFT JOIN spend_periods d ON d.scope = 'user:' || u.id
                    AND d.period_kind = 'day' AND d.period_start = $2
               LEFT JOIN spend_periods m ON m.scope = 'user:' || u.id
                    AND m.period_kind = 'month' AND m.period_start = $3
               WHERE u.id = $1"#,
            user_id,
            day,
            month(day)
        )
        .fetch_one(&self.pool)
        .await?;
        let percent = |used: i64, limit: i64| (used * 100 / limit.max(1)).clamp(0, 100);
        let tomorrow = day.succ_opt().unwrap_or(day);
        Ok(MyUsage {
            day_percent: percent(row.day, row.day_limit)
                .max(percent(row.requests.into(), row.request_limit.into()))
                .max(percent(row.tokens, row.token_limit)),
            month_percent: percent(row.month, row.month_limit),
            requests_today: row.requests,
            requests_per_day: row.request_limit,
            tokens_today: row.tokens,
            tokens_per_day: row.token_limit,
            tokens_this_month: row.month_tokens,
            resets_at: tomorrow.and_time(chrono::NaiveTime::MIN).and_utc(),
        })
    }
}
