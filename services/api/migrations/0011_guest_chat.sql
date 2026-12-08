-- Anonymous visitors get a small number of free messages before signing in.
-- Only token hashes are stored, matching sessions.
CREATE TABLE guest_sessions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    token_hash bytea NOT NULL UNIQUE CHECK (length(token_hash) = 32),
    message_count integer NOT NULL DEFAULT 0 CHECK (message_count >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX guest_sessions_last_seen ON guest_sessions (last_seen_at);
