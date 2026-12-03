CREATE TABLE ai_providers (
    code text PRIMARY KEY,
    name text NOT NULL,
    -- Kill switch. Read before every call.
    enabled boolean NOT NULL DEFAULT true,
    -- Extra limits, on top of the whole-site budget. Empty means none.
    daily_limit_micros bigint CHECK (daily_limit_micros >= 0),
    monthly_limit_micros bigint CHECK (monthly_limit_micros >= 0)
);

CREATE TABLE ai_models (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    provider_code text NOT NULL REFERENCES ai_providers (code),
    remote_id text NOT NULL,
    name text NOT NULL,
    enabled boolean NOT NULL DEFAULT true,
    sort_order integer NOT NULL DEFAULT 0,
    context_tokens integer NOT NULL CHECK (context_tokens > 0),
    max_output_tokens integer NOT NULL CHECK (max_output_tokens > 0),
    UNIQUE (provider_code, remote_id)
);

-- One micro is a millionth of a US dollar.
CREATE TABLE model_prices (
    model_id uuid NOT NULL REFERENCES ai_models (id) ON DELETE CASCADE,
    effective_from timestamptz NOT NULL,
    input_micros_per_million bigint NOT NULL CHECK (input_micros_per_million >= 0),
    cached_micros_per_million bigint NOT NULL CHECK (cached_micros_per_million >= 0),
    output_micros_per_million bigint NOT NULL CHECK (output_micros_per_million >= 0),
    PRIMARY KEY (model_id, effective_from)
);

CREATE TABLE plans (
    code text PRIMARY KEY,
    daily_limit_micros bigint NOT NULL CHECK (daily_limit_micros >= 0),
    monthly_limit_micros bigint NOT NULL CHECK (monthly_limit_micros >= 0),
    daily_request_limit integer NOT NULL CHECK (daily_request_limit >= 0)
);
INSERT INTO plans VALUES ('free', 50000, 500000, 50);

CREATE TABLE plan_models (
    plan_code text NOT NULL REFERENCES plans (code),
    model_id uuid NOT NULL REFERENCES ai_models (id) ON DELETE CASCADE,
    PRIMARY KEY (plan_code, model_id)
);

ALTER TABLE users ADD COLUMN plan_code text NOT NULL DEFAULT 'free' REFERENCES plans (code);

-- One row. Turning it off stops all AI calls.
CREATE TABLE ai_switch (
    only_row boolean PRIMARY KEY DEFAULT true CHECK (only_row),
    enabled boolean NOT NULL DEFAULT true
);
INSERT INTO ai_switch DEFAULT VALUES;

-- Totals for 'site', 'provider:<code>' and 'user:<id>'. Dates are UTC.
CREATE TABLE spend_periods (
    scope text NOT NULL,
    period_kind text NOT NULL CHECK (period_kind IN ('day', 'month')),
    period_start date NOT NULL,
    reserved_micros bigint NOT NULL DEFAULT 0 CHECK (reserved_micros >= 0),
    spent_micros bigint NOT NULL DEFAULT 0 CHECK (spent_micros >= 0),
    request_count integer NOT NULL DEFAULT 0,
    PRIMARY KEY (scope, period_kind, period_start)
);

CREATE TABLE conversations (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    title text NOT NULL DEFAULT '' CHECK (length(title) <= 200),
    active_leaf_id uuid,
    last_message_at timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz,
    deleted_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX conversations_recent ON conversations (user_id, last_message_at DESC, id DESC)
    WHERE deleted_at IS NULL;

CREATE TABLE messages (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    conversation_id uuid NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    parent_id uuid,
    role text NOT NULL CHECK (role IN ('user', 'assistant')),
    parts jsonb NOT NULL,
    search_text text NOT NULL DEFAULT '',
    status text NOT NULL CHECK (status IN ('running', 'complete', 'cancelled', 'failed', 'interrupted')),
    source text NOT NULL DEFAULT 'web' CHECK (source IN ('web', 'mobile', 'device')),
    model_id uuid REFERENCES ai_models (id),
    provider_state jsonb,
    deleted_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (conversation_id, id),
    FOREIGN KEY (conversation_id, parent_id) REFERENCES messages (conversation_id, id)
);
CREATE INDEX messages_by_parent ON messages (conversation_id, parent_id);

ALTER TABLE conversations ADD FOREIGN KEY (id, active_leaf_id)
    REFERENCES messages (conversation_id, id) DEFERRABLE INITIALLY DEFERRED;

-- Rows survive when a chat is erased, so money totals stay right.
CREATE TABLE generations (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users (id),
    conversation_id uuid REFERENCES conversations (id) ON DELETE SET NULL,
    user_message_id uuid REFERENCES messages (id) ON DELETE SET NULL,
    assistant_message_id uuid REFERENCES messages (id) ON DELETE SET NULL,
    model_id uuid NOT NULL REFERENCES ai_models (id),
    status text NOT NULL DEFAULT 'running'
        CHECK (status IN ('running', 'complete', 'cancelled', 'failed', 'interrupted')),
    idempotency_key text NOT NULL CHECK (length(idempotency_key) BETWEEN 8 AND 100),
    error_code text,
    reserved_micros bigint NOT NULL CHECK (reserved_micros >= 0),
    lease_expires_at timestamptz NOT NULL,
    started_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz,
    UNIQUE (user_id, idempotency_key)
);
CREATE UNIQUE INDEX generations_one_running ON generations (conversation_id) WHERE status = 'running';
CREATE INDEX generations_leases ON generations (lease_expires_at) WHERE status = 'running';

CREATE TABLE usage_records (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users (id),
    generation_id uuid NOT NULL UNIQUE REFERENCES generations (id),
    model_id uuid NOT NULL REFERENCES ai_models (id),
    input_tokens bigint NOT NULL,
    cached_tokens bigint NOT NULL,
    output_tokens bigint NOT NULL,
    reasoning_tokens bigint NOT NULL,
    cost_micros bigint NOT NULL CHECK (cost_micros >= 0),
    is_estimated boolean NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX usage_records_by_user ON usage_records (user_id, created_at);

-- Prices from Google's paid tier, read 3 December 2026.
INSERT INTO ai_providers (code, name) VALUES ('gemini', 'Google'), ('fake', 'Test');
INSERT INTO ai_models (provider_code, remote_id, name, sort_order, context_tokens, max_output_tokens) VALUES
    ('gemini', 'gemini-3.5-flash-lite', 'Gemini 3.5 Flash-Lite', 1, 1048576, 65536),
    ('gemini', 'gemini-3.8-flash', 'Gemini 3.8 Flash', 2, 1048576, 65536),
    ('fake', 'fake', 'Test AI (not real)', 9, 100000, 4096);
INSERT INTO model_prices
SELECT m.id, p.start::timestamptz, p.input, p.cached, p.output
FROM (VALUES
    ('gemini-3.5-flash-lite', '2026-01-01 00:00+00', 300000, 30000, 2500000),
    ('gemini-3.8-flash', '2026-01-01 00:00+00', 750000, 75000, 3750000),
    ('gemini-3.8-flash', '2027-01-01 00:00+00', 1500000, 150000, 7500000),
    ('fake', '2026-01-01 00:00+00', 0, 0, 0)
) AS p (model, start, input, cached, output)
JOIN ai_models m ON m.remote_id = p.model;
INSERT INTO plan_models SELECT 'free', id FROM ai_models;
