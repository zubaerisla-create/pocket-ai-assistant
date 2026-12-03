#!/usr/bin/env bash
# Applies migrations to the local database, then saves SQL checks to .sqlx.
set -euo pipefail
cd "$(dirname "$0")/.."
set -a; source .env; set +a
export DATABASE_URL="postgres://owner:${DB_OWNER_PASSWORD}@127.0.0.1:${DB_PORT}/${DB_NAME}"
cd services/api
sqlx migrate run
cargo sqlx prepare --workspace
