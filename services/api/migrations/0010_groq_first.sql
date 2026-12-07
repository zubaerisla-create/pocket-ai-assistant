-- Groq answers in about a second, so it comes first in the chat's list and is
-- the default. When a model runs out of tokens, the next in this order answers.
-- The local model on the server's processor is slowest, so it is the last resort.
UPDATE ai_providers SET sort_order = -10 WHERE code = 'groq';
UPDATE ai_providers SET sort_order = 1000 WHERE code = 'local';

-- Groq counts tokens per model, so a smaller model there is the first fallback.
INSERT INTO ai_models (provider_code, remote_id, name, sort_order, context_tokens, max_output_tokens) VALUES
    ('groq', 'openai/gpt-oss-20b', 'GPT-OSS 20B (Groq)', 73, 131072, 8192)
ON CONFLICT (provider_code, remote_id) DO NOTHING;

INSERT INTO model_prices
SELECT id, '2026-01-01 00:00+00', 0, 0, 0 FROM ai_models
WHERE provider_code = 'groq' AND remote_id = 'openai/gpt-oss-20b'
ON CONFLICT DO NOTHING;

INSERT INTO plan_models
SELECT p.code, m.id FROM plans p CROSS JOIN ai_models m
WHERE m.provider_code = 'groq' AND m.remote_id = 'openai/gpt-oss-20b'
ON CONFLICT DO NOTHING;
