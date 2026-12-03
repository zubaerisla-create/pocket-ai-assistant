#!/usr/bin/env bash
# Applies migrations to the local database, then saves SQL checks to .sqlx.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
DATABASE_URL="postgres://owner:$(env_value DB_OWNER_PASSWORD)@127.0.0.1:$(env_value DB_PORT)/$(env_value DB_NAME)"
export DATABASE_URL
cd services/api
# Without --no-dotenv, sqlx can print .env lines, including passwords.
sqlx migrate run --no-dotenv
cargo sqlx prepare --no-dotenv --workspace
