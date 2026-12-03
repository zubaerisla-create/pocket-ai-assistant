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
git archive "$tag" compose.yaml compose.prod.yaml infrastructure | ssh -o BatchMode=yes "$server" 'tar -x -C /opt/pocket'
ssh -o BatchMode=yes "$server" "cd /opt/pocket && sed -i '/^IMAGE_TAG=/d' .env && echo IMAGE_TAG=$tag >> .env && docker compose -f compose.yaml -f compose.prod.yaml up -d --wait"
echo "Deployed ${tag:0:7}."
