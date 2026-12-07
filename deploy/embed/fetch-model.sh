#!/usr/bin/env bash
# Lädt das Embedding-Modell (multilingual-e5-small, int8 ONNX) und die ONNX Runtime
# nach MODEL_DIR (Default /var/lib/blossom/models). Einmalig ausführen, danach in
# config.toml `embed.model_dir` setzen und blossomd neu starten (ADR 0004).
#
#   sudo -u blossom deploy/embed/fetch-model.sh [MODEL_DIR]
#
# Überschreibbar: MODEL_URL, TOKENIZER_URL, ORT_VERSION (z. B. 1.24.1).
set -euo pipefail

MODEL_DIR="${1:-/var/lib/blossom/models}"
MODEL_URL="${MODEL_URL:-https://huggingface.co/Xenova/multilingual-e5-small/resolve/main/onnx/model_quantized.onnx}"
TOKENIZER_URL="${TOKENIZER_URL:-https://huggingface.co/Xenova/multilingual-e5-small/resolve/main/tokenizer.json}"

case "$(uname -m)" in
    aarch64 | arm64) ORT_ARCH=aarch64 ;;
    x86_64) ORT_ARCH=x64 ;;
    *) echo "unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac

if [[ -z "${ORT_VERSION:-}" ]]; then
    ORT_VERSION="$(curl -fsSL https://api.github.com/repos/microsoft/onnxruntime/releases/latest \
        | sed -n 's/.*"tag_name": *"v\([^"]*\)".*/\1/p' | head -n1)"
fi
[[ -n "$ORT_VERSION" ]] || { echo "could not determine ONNX Runtime version; set ORT_VERSION" >&2; exit 1; }

mkdir -p "$MODEL_DIR"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "model      <- $MODEL_URL"
curl -fL --retry 3 -o "$tmp/model.onnx" "$MODEL_URL"
echo "tokenizer  <- $TOKENIZER_URL"
curl -fL --retry 3 -o "$tmp/tokenizer.json" "$TOKENIZER_URL"

ort="onnxruntime-linux-${ORT_ARCH}-${ORT_VERSION}"
echo "runtime    <- $ort"
curl -fL --retry 3 -o "$tmp/ort.tgz" \
    "https://github.com/microsoft/onnxruntime/releases/download/v${ORT_VERSION}/${ort}.tgz"
tar -xzf "$tmp/ort.tgz" -C "$tmp"
lib="$(find "$tmp/$ort/lib" -name 'libonnxruntime.so.*' -type f | head -n1)"
[[ -n "$lib" ]] || { echo "libonnxruntime.so not found in archive" >&2; exit 1; }

install -m 0644 "$tmp/model.onnx" "$MODEL_DIR/model.onnx"
install -m 0644 "$tmp/tokenizer.json" "$MODEL_DIR/tokenizer.json"
install -m 0644 "$lib" "$MODEL_DIR/libonnxruntime.so"

echo
sha256sum "$MODEL_DIR/model.onnx" "$MODEL_DIR/tokenizer.json" "$MODEL_DIR/libonnxruntime.so"
du -sh "$MODEL_DIR"
echo "Done. Set embed.model_dir = \"$MODEL_DIR\" in config.toml and restart blossomd."
