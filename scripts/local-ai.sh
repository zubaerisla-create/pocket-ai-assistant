#!/usr/bin/env bash
# Downloads the AI files once, then starts the site with AI on this machine.
# Usage: ./scripts/local-ai.sh [extra compose file]
set -euo pipefail
cd "$(dirname "$0")/.."
grep -q '^SEARXNG_SECRET=' .env || echo "SEARXNG_SECRET=$(openssl rand -hex 32)" >> .env

fetch() { # file, address, sha256
  if [[ ! -f "$1" ]]; then
    mkdir -p "$(dirname "$1")"
    curl -fSL --retry 3 -o "$1.part" "$2"
    echo "$3  $1.part" | sha256sum --check --quiet
    mv "$1.part" "$1"
  fi
}
voices=https://huggingface.co/rhasspy/piper-voices/resolve/main
[[ "$(sed -n "s/^COMPOSE_PROFILES=//p" .env)" != *hearing* ]] || fetch data/ai/whisper/ggml-large-v3-turbo-q5_0.bin https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin 394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2
fetch data/ai/piper/bn_BD-google-medium.onnx $voices/bn/bn_BD/google/medium/bn_BD-google-medium.onnx 825dd8c2315957e0287a14b9744eca1852a688bc369ae33cf8d005b28d9e4ab1
fetch data/ai/piper/bn_BD-google-medium.onnx.json $voices/bn/bn_BD/google/medium/bn_BD-google-medium.onnx.json d33f871f293f8351498884ee61b23eba39daf92e760e997d7532d819258788fb
fetch data/ai/piper/en_US-lessac-medium.onnx $voices/en/en_US/lessac/medium/en_US-lessac-medium.onnx 5efe09e69902187827af646e1a6e9d269dee769f9877d17b16b1b46eeaaf019f
fetch data/ai/piper/en_US-lessac-medium.onnx.json $voices/en/en_US/lessac/medium/en_US-lessac-medium.onnx.json efe19c417bed055f2d69908248c6ba650fa135bc868b0e6abb3da181dab690a0
# A natural Bangla voice, trained on Bangladeshi speakers.
bangla=https://huggingface.co/EMTIAZZ/bangladeshi-bangla-tts-vits/resolve/1b5744da223d5079b81ab813a6e1554d7f27f098
fetch data/ai/bangla/model.pth $bangla/pytorch_model.pth 40f879355474f8ff9c6a8fbc86b00e7053d3f761308fe6bf4d3ea3bc53d07259
fetch data/ai/bangla/config.json $bangla/config.json 096a77e521c0817b093587f73397410adb8976393e21ca8181ae181e9daaaa46
chmod -R a+rX data/ai

compose=(docker compose -f compose.yaml)
for file in "$@"; do compose+=(-f "$file"); done
compose+=(-f compose.ai.yaml)
"${compose[@]}" up -d --wait ollama
model=$(sed -n 's/^LOCAL_AI_MODEL=//p' .env | tail -1)
"${compose[@]}" exec -T ollama ollama pull "${model:-qwen3:4b}" </dev/null
embed=$(grep -q '^LOCAL_EMBED_MODEL=' .env && sed -n 's/^LOCAL_EMBED_MODEL=//p' .env | tail -1 || echo qwen3-embedding:0.6b)
[[ -z "$embed" ]] || "${compose[@]}" exec -T ollama ollama pull "$embed" </dev/null
# One at a time: together they can use up the memory.
for service in piper migrate web; do "${compose[@]}" build "$service"; done
"${compose[@]}" up -d --wait
echo "Local AI is running."
