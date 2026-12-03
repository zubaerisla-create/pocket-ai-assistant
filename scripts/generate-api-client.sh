#!/usr/bin/env bash
# Rust code -> OpenAPI file -> TypeScript types.
set -euo pipefail
cd "$(dirname "$0")/.."
(cd services/api && SQLX_OFFLINE=true cargo run --quiet --locked --bin server -- openapi) > packages/api-client/openapi.json
pnpm --filter @assistant/api-client generate
