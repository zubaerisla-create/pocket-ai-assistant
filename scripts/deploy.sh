#!/usr/bin/env bash
# Puts the current commit on the VPS, using the images GitHub built and tested.
# Usage: ./scripts/deploy.sh root@SERVER
set -euo pipefail
cd "$(dirname "$0")/.."
server=${1:?usage: ./scripts/deploy.sh root@SERVER}
tag=$(git rev-parse HEAD)
[[ -z "$(git status --porcelain)" ]] || { echo "Commit your changes first."; exit 1; }
run=$(gh run list --branch main --commit "$tag" --status success --limit 1 --json databaseId --jq '.[0].databaseId')
[[ -n "$run" ]] || { echo "GitHub has no successful build of this commit."; exit 1; }

dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
gh run download "$run" --name images --dir "$dir"
ssh -o BatchMode=yes "$server" 'mkdir -p /opt/pocket && test -f /opt/pocket/.env' || { echo "The server has no /opt/pocket/.env yet."; exit 1; }
gzip -dc "$dir/images.tar.gz" | gzip -1 | ssh -o BatchMode=yes "$server" 'gunzip | docker load'
git archive "$tag" compose.yaml compose.ai.yaml compose.prod.yaml infrastructure | ssh -o BatchMode=yes "$server" 'tar -x -C /opt/pocket'
# Voices, once. Run ./scripts/local-ai.sh on this computer first to download them.
ssh -o BatchMode=yes "$server" 'test -d /opt/pocket/data/ai/piper' || {
  [[ -f data/ai/piper/bn_BD-google-medium.onnx ]] || { echo "The voice files are missing here."; exit 1; }
  tar -c --owner=0 --group=0 data/ai/piper | ssh -o BatchMode=yes "$server" 'tar -x --no-same-owner -C /opt/pocket'
}
# The local models stay off on a server until LOCAL_AI_MODEL (e.g. qwen3:1.7b) and
# LOCAL_EMBED_MODEL (e.g. qwen3-embedding:0.6b) are filled there.
ssh -o BatchMode=yes "$server" 'cd /opt/pocket && { grep -q ^SEARXNG_SECRET= .env || echo "SEARXNG_SECRET=$(openssl rand -hex 32)" >> .env; grep -q ^LOCAL_AI_MODEL= .env || echo LOCAL_AI_MODEL= >> .env; grep -q ^LOCAL_EMBED_MODEL= .env || echo LOCAL_EMBED_MODEL= >> .env; }'
ssh -o BatchMode=yes "$server" "cd /opt/pocket && sed -i '/^IMAGE_TAG=/d' .env && echo IMAGE_TAG=$tag >> .env"
ssh -o BatchMode=yes "$server" bash -s <<'EOF'
set -euo pipefail
cd /opt/pocket
compose=(docker compose -f compose.yaml -f compose.ai.yaml -f compose.prod.yaml)
model=$(sed -n 's/^LOCAL_AI_MODEL=//p' .env | tail -1)
embed=$(sed -n 's/^LOCAL_EMBED_MODEL=//p' .env | tail -1)
if [[ -n "$model" ]]; then
  compose+=(--profile model)
  "${compose[@]}" up -d --wait ollama
  "${compose[@]}" exec -T ollama ollama pull "$model" </dev/null
  [[ -z "$embed" ]] || "${compose[@]}" exec -T ollama ollama pull "$embed" </dev/null
fi
"${compose[@]}" up -d --wait
EOF
echo "Deployed ${tag:0:7}."
