-- What the assistant did for an answer (steps and sources), shown under it.
ALTER TABLE messages ADD COLUMN activity jsonb;

-- Facts a person asked the assistant to remember.
CREATE TABLE memories (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    text text NOT NULL CHECK (length(text) BETWEEN 1 AND 500),
    -- Empty when no embedding model was running when it was saved.
    embedding real[],
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX memories_by_user ON memories (user_id, created_at DESC);

-- Text a person gave the assistant to answer from.
CREATE TABLE documents (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    title text NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    chars integer NOT NULL CHECK (chars >= 0),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX documents_by_user ON documents (user_id, created_at DESC);

CREATE TABLE document_chunks (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    document_id uuid NOT NULL REFERENCES documents (id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    position integer NOT NULL,
    text text NOT NULL,
    embedding real[]
);
CREATE INDEX document_chunks_by_user ON document_chunks (user_id);
