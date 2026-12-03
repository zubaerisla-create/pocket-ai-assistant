#!/usr/bin/env bash
# Saves an AI key in .env without showing it, then restarts the API.
# Usage: ./scripts/set-ai-key.sh gemini
set -euo pipefail
cd "$(dirname "$0")/.."
[[ -f .env ]] || { echo "Run ./scripts/setup.sh first."; exit 1; }
case "${1:-}" in
  gemini) name=GEMINI_API_KEY; paid=GEMINI_PAID ;;
  *) echo "Usage: ./scripts/set-ai-key.sh gemini   (other providers come in Phase 6)"; exit 1 ;;
esac

read -rsp "Paste the $1 API key (it stays hidden), then press Enter: " key
echo
key=${key//[[:space:]]/}
[[ "$key" =~ ^[A-Za-z0-9._-]{20,200}$ ]] || { echo "That does not look like a key. Nothing changed."; exit 1; }
read -rp "Is this a paid key? (y/N): " answer
[[ "$answer" == [yY] ]] && is_paid=true || is_paid=false
read -rp "Most to spend per day, in US dollars: " day
read -rp "Most to spend per month, in US dollars: " month
for amount in "$day" "$month"; do
  [[ "$amount" =~ ^[0-9]+(\.[0-9]+)?$ ]] || { echo "Write a number, such as 1 or 2.50. Nothing changed."; exit 1; }
done

umask 077
new=$(mktemp .env.XXXXXX)
trap 'rm -f "$new"' EXIT
grep -vE "^($name|$paid|AI_DAILY_BUDGET_USD|AI_MONTHLY_BUDGET_USD)=" .env > "$new" || true
# Keeps the next line separate if .env does not end with a line break.
[[ -z "$(tail -c1 "$new")" ]] || echo >> "$new"
printf '%s=%s\n' "$name" "$key" "$paid" "$is_paid" AI_DAILY_BUDGET_USD "$day" AI_MONTHLY_BUDGET_USD "$month" >> "$new"
mv "$new" .env
echo "Saved in .env."

if [[ -z "${SKIP_RESTART:-}" ]]; then
  docker compose up -d --wait api
  echo "Ready. Reload the site and choose the model."
fi
