#!/usr/bin/env bash
# Signs up, confirms the email, logs in and out on the running local site.
set -euo pipefail
U=${1:-http://localhost:8080}; MAIL=${2:-http://localhost:8026}
# With real email on, this test would mail strangers.
cd "$(dirname "$0")/.."
if grep -qE '^APP_PASSWORD=.' .env || ! grep -qE '^SMTP_URL=smtp://mailpit' .env; then
  echo "Real email is on, so this test will not run."; exit 1
fi
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
EMAIL="smoke-$(openssl rand -hex 6)@example.com"; PASS=$(openssl rand -hex 12); CSRF=none
expect() { [[ "$2" == "$3" ]] && echo "ok    $1" || { echo "FAIL  $1: got $2, wanted $3"; exit 1; }; }
post() { curl -s -b "$D/jar" -c "$D/jar" -o /dev/null -w '%{http_code}' -H "Origin: $U" -H 'Content-Type: application/json' -H "X-CSRF-Token: $CSRF" -d "$2" "$U/api/v1$1"; }
page() { curl -s -b "$D/jar" -o /dev/null -w '%{http_code}' "$U$1"; }

expect "home opens guest chat" "$(page /)" 200
expect "settings needs login" "$(page /settings)" 307
expect "sign up" "$(post /auth/register "{\"email\":\"$EMAIL\",\"password\":\"$PASS\",\"display_name\":\"Smoke\",\"country\":\"BD\",\"is_adult\":true}")" 202
for _ in $(seq 20); do
  ID=$(curl -s "$MAIL/api/v1/search?query=to:$EMAIL" | grep -oE '"ID":"[^"]+"' | head -1 | cut -d'"' -f4 || true)
  [[ -n "$ID" ]] && break; sleep 0.5
done
[[ -n "$ID" ]] || { echo "FAIL  email did not arrive"; exit 1; }
LINK=$(curl -s "$MAIL/api/v1/message/$ID" | grep -oE 'verify-email#[0-9a-f]{64}' | head -1 | cut -d'#' -f2)
expect "log in" "$(post /auth/login "{\"email\":\"$EMAIL\",\"password\":\"$PASS\"}")" 204
expect "home" "$(page /)" 200
expect "confirm email" "$(post /auth/verify-email "{\"token\":\"$LINK\"}")" 204
expect "settings" "$(page /settings)" 200
CSRF=$(curl -s -b "$D/jar" "$U/api/v1/auth/csrf" | grep -oE '[0-9a-f]{64}')
expect "log out" "$(post /auth/logout '{}')" 204
expect "settings needs login again" "$(page /settings)" 307
