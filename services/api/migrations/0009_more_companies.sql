-- Cloudflare's address names the account, so its key comes with one.
ALTER TABLE ai_providers
    ADD COLUMN account_id text CHECK (account_id ~ '^[A-Za-z0-9]{8,64}$');

INSERT INTO ai_providers (code, name, sort_order) VALUES
    ('zai', 'Z.ai (GLM)', 72),
    ('cohere', 'Cohere', 74),
    ('cloudflare', 'Cloudflare Workers AI', 76);

-- Groq no longer offers Llama 3.3 70B (checked 6 December 2026).
UPDATE ai_models SET enabled = false
WHERE provider_code = 'groq' AND remote_id = 'llama-3.3-70b-versatile';

-- A start; saving a key hides any of these the key cannot use, and the admin
-- page lists every model the company offers.
INSERT INTO ai_models (provider_code, remote_id, name, sort_order, context_tokens, max_output_tokens) VALUES
    ('groq', 'openai/gpt-oss-120b', 'GPT-OSS 120B (Groq)', 71, 131072, 8192),
    ('groq', 'qwen/qwen3.8-27b', 'Qwen 3.8 27B (Groq)', 72, 131072, 8192),
    ('zai', 'glm-4.6', 'GLM-4.6', 73, 128000, 8192),
    ('zai', 'glm-4.5-flash', 'GLM-4.5 Flash', 74, 128000, 8192),
    ('cohere', 'command-a-03-2025', 'Command A', 75, 256000, 8000),
    ('cohere', 'command-r7b-12-2024', 'Command R7B', 76, 128000, 4000),
    ('cloudflare', '@cf/openai/gpt-oss-120b', 'GPT-OSS 120B (Cloudflare)', 77, 128000, 8192),
    ('cloudflare', '@cf/meta/llama-3.3-70b-instruct-fp8-fast', 'Llama 3.3 70B (Cloudflare)', 78, 24000, 4096)
ON CONFLICT (provider_code, remote_id) DO NOTHING;

INSERT INTO model_prices
SELECT id, '2026-01-01 00:00+00', 0, 0, 0 FROM ai_models
WHERE provider_code IN ('groq', 'zai', 'cohere', 'cloudflare')
ON CONFLICT DO NOTHING;

INSERT INTO plan_models
SELECT p.code, m.id FROM plans p CROSS JOIN ai_models m
WHERE m.provider_code IN ('groq', 'zai', 'cohere', 'cloudflare')
ON CONFLICT DO NOTHING;
