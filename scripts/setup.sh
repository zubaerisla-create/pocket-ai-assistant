#!/usr/bin/env bash
# Creates .env with random passwords. Never replaces an existing .env.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -e .env ]]; then
  echo ".env already exists; nothing changed."
  exit 0
fi
umask 077
owner=$(openssl rand -hex 24)
app=$(openssl rand -hex 24)
sed -e "s/^DB_OWNER_PASSWORD=.*/DB_OWNER_PASSWORD=$owner/" \
    -e "s/^DB_APP_PASSWORD=.*/DB_APP_PASSWORD=$app/" .env.example > .env
echo "Created .env"
