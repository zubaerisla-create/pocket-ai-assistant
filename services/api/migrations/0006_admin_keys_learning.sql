-- Token limits per day: a plan's default, and an admin's choice per person.
ALTER TABLE plans ADD COLUMN daily_token_limit bigint NOT NULL DEFAULT 200000
    CHECK (daily_token_limit >= 0);
UPDATE plans SET daily_request_limit = 100 WHERE code = 'free';
-- Empty means the plan's limit.
ALTER TABLE users
    ADD COLUMN daily_request_limit integer CHECK (daily_request_limit >= 0),
    ADD COLUMN daily_token_limit bigint CHECK (daily_token_limit >= 0);
ALTER TABLE spend_periods
    ADD COLUMN reserved_tokens bigint NOT NULL DEFAULT 0 CHECK (reserved_tokens >= 0),
    ADD COLUMN used_tokens bigint NOT NULL DEFAULT 0 CHECK (used_tokens >= 0);

-- Keys for using the assistant from other apps. Only a hash is kept.
CREATE TABLE api_keys (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name text NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    -- The first letters, so people can tell their keys apart.
    prefix text NOT NULL,
    key_hash bytea NOT NULL UNIQUE,
    last_used_at timestamptz,
    revoked_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX api_keys_by_user ON api_keys (user_id, created_at DESC);

-- Chats made through a key are not listed in the app.
ALTER TABLE conversations ADD COLUMN via_api boolean NOT NULL DEFAULT false;

-- A person's thumbs up or down on an answer.
CREATE TABLE answer_ratings (
    message_id uuid PRIMARY KEY REFERENCES messages (id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    rating smallint NOT NULL CHECK (rating IN (-1, 1)),
    created_at timestamptz NOT NULL DEFAULT now()
);

-- Answers researched on the internet, kept for everyone and reused later.
-- Only public facts: answers that used a person's memory or files are never kept.
CREATE TABLE learned_answers (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    message_id uuid UNIQUE REFERENCES messages (id) ON DELETE SET NULL,
    question text NOT NULL,
    answer text NOT NULL,
    sources jsonb NOT NULL,
    language text NOT NULL CHECK (language IN ('bangla', 'banglish', 'english')),
    needs_fresh boolean NOT NULL,
    embedding real[],
    uses integer NOT NULL DEFAULT 0,
    good integer NOT NULL DEFAULT 0,
    bad integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX learned_answers_recent ON learned_answers (created_at DESC);
-- Answers given again from what was learned, so their ratings count too.
CREATE TABLE learned_uses (
    message_id uuid PRIMARY KEY REFERENCES messages (id) ON DELETE CASCADE,
    learned_id uuid NOT NULL REFERENCES learned_answers (id) ON DELETE CASCADE
);

-- Tokens held for an answer until it finishes, like reserved_micros.
ALTER TABLE generations ADD COLUMN reserved_tokens bigint NOT NULL DEFAULT 0
    CHECK (reserved_tokens >= 0);
