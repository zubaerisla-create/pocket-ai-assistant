# Database

PostgreSQL. IDs are UUIDv7, so they sort by time. All times are `timestamptz`. Money is stored as whole micro-dollars (1 USD = 1,000,000), never as decimals.

## ER diagram: tables for Phases 2–5

```mermaid
erDiagram
  plans ||--o{ users : "limits"
  users ||--|| user_preferences : has
  users ||--o{ sessions : has
  users ||--o{ one_time_tokens : has
  sessions ||--o{ refresh_token_history : "used tokens"
  users ||--o{ conversations : owns
  conversations ||--o{ messages : contains
  messages ||--o{ messages : "parent of"
  ai_providers ||--o{ ai_models : offers
  ai_models ||--o{ model_prices : "priced by"
  plans ||--o{ plan_models : allows
  ai_models ||--o{ plan_models : "allowed in"
  ai_models ||--o{ messages : wrote
  messages ||--o{ generations : "answered by"
  users ||--o{ generations : requests
  generations ||--o| usage_records : bills
  users ||--o{ usage_records : spends
  users ||--o{ usage_periods : "totals"

  users {
    uuid id PK
    citext email UK
    text password_hash
    text display_name
    text role "user or admin"
    uuid plan_id FK
    timestamptz email_verified_at
    timestamptz disabled_at
    timestamptz deleted_at
  }
  user_preferences {
    uuid user_id PK, FK
    uuid default_model_id FK
    text theme
    text locale
    text custom_instructions
  }
  sessions {
    uuid id PK
    uuid user_id FK
    text kind "web, native, device"
    bytea token_hash UK
    bytea refresh_hash UK
    text user_agent
    timestamptz last_seen_at
    timestamptz expires_at
    timestamptz revoked_at
  }
  refresh_token_history {
    bytea token_hash PK
    uuid session_id FK
    timestamptz rotated_at
  }
  one_time_tokens {
    uuid id PK
    uuid user_id FK
    text purpose "verify or reset"
    bytea token_hash UK
    timestamptz expires_at
    timestamptz used_at
  }
  conversations {
    uuid id PK
    uuid user_id FK
    text title
    uuid active_leaf_id FK
    timestamptz last_message_at
    timestamptz archived_at
    timestamptz deleted_at
  }
  messages {
    uuid id PK
    uuid conversation_id FK
    uuid parent_id FK
    text role "user or assistant"
    jsonb parts
    text search_text
    text status
    text source "web, mobile, device"
    uuid model_id FK
    jsonb provider_state
    timestamptz deleted_at
  }
  generations {
    uuid id PK
    uuid user_id FK
    uuid conversation_id FK
    uuid assistant_message_id FK
    uuid model_id FK
    text status
    text idempotency_key
    text error_code
    bigint reserved_micros
    timestamptz lease_expires_at
    timestamptz started_at
    timestamptz finished_at
  }
  usage_records {
    uuid id PK
    uuid user_id FK
    uuid generation_id FK, UK
    uuid model_id FK
    bigint input_tokens
    bigint cached_tokens
    bigint output_tokens
    bigint reasoning_tokens
    bigint cost_micros
    boolean is_estimated
    timestamptz created_at
  }
  usage_periods {
    uuid user_id PK, FK
    text period_kind PK "day or month"
    date period_start PK
    bigint reserved_micros
    bigint spent_micros
    integer request_count
  }
  plans {
    uuid id PK
    text code UK
    bigint daily_limit_micros
    bigint monthly_limit_micros
    integer daily_request_limit
  }
  plan_models {
    uuid plan_id PK, FK
    uuid model_id PK, FK
  }
  ai_providers {
    uuid id PK
    text code UK
    text name
    boolean enabled
  }
  ai_models {
    uuid id PK
    uuid provider_id FK
    text remote_id
    text name
    boolean enabled
    jsonb capabilities
    integer context_tokens
    integer max_output_tokens
  }
  model_prices {
    uuid id PK
    uuid model_id FK
    timestamptz effective_from
    bigint input_micros_per_million
    bigint cached_micros_per_million
    bigint output_micros_per_million
  }
```

Not drawn: `created_at` and `updated_at`; `spend_limits` and `spend_periods`, which hold limits and totals for the site and each provider; `kill_switches` for site, provider and model.

## Key decisions
- **Messages form a tree.** Editing or regenerating adds a sibling and never destroys the old text. `active_leaf_id` marks the branch on screen. The first interface shows only that branch, then adds a "2 / 3" switcher.
- **Deleting a message** also hides everything below it, so no answer is left without its question.
- **`parts` is JSON**, because messages will later hold images and audio. `search_text` is the plain text for search.
- **Prices have start dates.** Gemini 3.8 Flash changes price on 1 January 2027, and old bills must not change.
- **Quota is measured in money**, because a token costs a different amount on each model.
- **No `user_profiles` table.** It would be one-to-one with `users` and hold almost nothing.
- **No API keys in the database.** They come from the environment.

## Important rules
| Rule | Enforced by |
|---|---|
| One running answer per conversation | Partial unique index on `generations(conversation_id)` where status is running |
| No double submit | Unique `(user_id, idempotency_key)` |
| A message's parent is in the same conversation | Composite foreign key `(conversation_id, parent_id)` |
| The active leaf is in that conversation | Composite foreign key, deferrable |
| Quota cannot be overspent by parallel requests | Conditional update on user, provider and site period rows, in one transaction |
| One charge per answer | Unique `usage_records.generation_id` |
| A user sees only their own data | Every repository query takes `user_id`; a mismatch returns 404 |

## Main indexes
- `conversations(user_id, last_message_at DESC, id DESC)` where not deleted
- `messages(conversation_id, created_at)` and `messages(conversation_id, parent_id)`
- Trigram (`pg_trgm`) search on `messages.search_text` and `conversations.title`. It works across languages, unlike English-only word stemming. Phase 5 measures speed for short words and non-Latin scripts.
- `usage_records(user_id, created_at)`
- `sessions(user_id)` where not revoked

## Deletion
Conversations, messages and accounts are hidden at once and permanently erased after 30 days by a daily job. Deleting an account ends all its sessions at once. Usage records lose the user link and conversation link but keep the totals for accounting; those columns allow null for this.

## Added later, not created now
| Phase | Table | Notes |
|---|---|---|
| 7 | `memories` | `user_id`, `content`, `kind`, `source_message_id`, `status`; a pgvector column can be added later |
| 8 | `devices`, `device_pairings` | `sessions` gains `device_id` |
| Billing | `subscriptions` | Links to the payment provider and sets `users.plan_id` |
| Attachments | `files` | Bytes live in object storage |

## Migrations
SQLx files, forward only, never edited after release. A separate deploy step runs them before the new server starts. Risky changes use three steps: add, copy, remove. CI runs all migrations on an empty database.
