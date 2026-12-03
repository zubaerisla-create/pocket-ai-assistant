#!/usr/bin/env bash
# Runs all backend checks. Needs the database: docker compose up -d --wait db
set -euo pipefail
cd "$(dirname "$0")/.."
set -a; source .env; set +a
export DATABASE_URL="postgres://owner:${DB_OWNER_PASSWORD}@127.0.0.1:${DB_PORT}/${DB_NAME}"
export SQLX_OFFLINE=true
cd services/api
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
