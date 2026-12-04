-- AI on our own machine. Which model runs is set by LOCAL_AI_MODEL.
INSERT INTO ai_providers (code, name) VALUES ('local', 'Own server');
INSERT INTO ai_models (provider_code, remote_id, name, sort_order, context_tokens, max_output_tokens)
VALUES ('local', 'local', 'Local AI', 0, 8192, 1024);
INSERT INTO model_prices
SELECT id, '2026-01-01 00:00+00', 0, 0, 0 FROM ai_models WHERE remote_id = 'local';
INSERT INTO plan_models SELECT 'free', id FROM ai_models WHERE remote_id = 'local';
