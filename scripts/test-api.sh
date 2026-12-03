#!/usr/bin/env bash
# Runs all backend checks. Needs the database: docker compose up -d --wait db
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
DATABASE_URL="postgres://owner:$(env_value DB_OWNER_PASSWORD)@127.0.0.1:$(env_value DB_PORT)/$(env_value DB_NAME)"
export DATABASE_URL
export SQLX_OFFLINE=true
cd services/api
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
