-- The admin can give each AI company a key on the admin page. Without a key,
-- its models stay out of the chat. The key is never sent back to a browser.
ALTER TABLE ai_providers
    ADD COLUMN api_key text CHECK (length(api_key) BETWEEN 8 AND 500),
    ADD COLUMN key_updated_at timestamptz,
    ADD COLUMN sort_order integer NOT NULL DEFAULT 50;

UPDATE ai_providers SET sort_order = 0 WHERE code = 'local';
UPDATE ai_providers SET sort_order = 10 WHERE code = 'gemini';
UPDATE ai_providers SET sort_order = 99 WHERE code = 'fake';

INSERT INTO ai_providers (code, name, sort_order) VALUES
    ('openai', 'OpenAI', 20),
    ('anthropic', 'Anthropic (Claude)', 30),
    ('xai', 'xAI (Grok)', 40),
    ('deepseek', 'DeepSeek', 50),
    ('mistral', 'Mistral', 60),
    ('groq', 'Groq', 70),
    ('openrouter', 'OpenRouter', 80);

-- A start; the admin can add any model the company offers, or hide these.
INSERT INTO ai_models (provider_code, remote_id, name, sort_order, context_tokens, max_output_tokens) VALUES
    ('openai', 'gpt-5', 'GPT-5', 20, 400000, 16384),
    ('openai', 'gpt-5-mini', 'GPT-5 mini', 21, 400000, 16384),
    ('anthropic', 'claude-opus-5-5', 'Claude Opus 5.5', 30, 200000, 16384),
    ('anthropic', 'claude-sonnet-5-5', 'Claude Sonnet 5.5', 31, 200000, 16384),
    ('anthropic', 'claude-haiku-5-5', 'Claude Haiku 5.5', 32, 200000, 16384),
    ('xai', 'grok-4', 'Grok 4', 40, 256000, 16384),
    ('xai', 'grok-3-mini', 'Grok 3 mini', 41, 131072, 16384),
    ('deepseek', 'deepseek-chat', 'DeepSeek Chat', 50, 128000, 8192),
    ('deepseek', 'deepseek-reasoner', 'DeepSeek Reasoner', 51, 128000, 16384),
    ('mistral', 'mistral-large-latest', 'Mistral Large', 60, 128000, 16384),
    ('mistral', 'mistral-small-latest', 'Mistral Small', 61, 128000, 16384),
    ('groq', 'llama-3.3-70b-versatile', 'Llama 3.3 70B (Groq)', 70, 131072, 8192),
    ('openrouter', 'openrouter/auto', 'OpenRouter Auto', 80, 128000, 8192);

-- The admin pays these companies directly; people are held back by the
-- question and token limits instead of money.
INSERT INTO model_prices
SELECT id, '2026-01-01 00:00+00', 0, 0, 0 FROM ai_models
WHERE provider_code IN ('openai', 'anthropic', 'xai', 'deepseek', 'mistral', 'groq', 'openrouter');

INSERT INTO plan_models
SELECT p.code, m.id FROM plans p CROSS JOIN ai_models m
WHERE m.provider_code IN ('openai', 'anthropic', 'xai', 'deepseek', 'mistral', 'groq', 'openrouter');
