#!/usr/bin/env bash
# Installiert Graphify (nur AST, ohne LLM) in ein eigenes venv, damit blossomd Code-Graphen
# selbst bauen kann (ADR 0019). Idempotent; braucht python3 mit venv und git.
#
#   deploy/code/install-graphify.sh            # nach /opt/blossom/graphify
#   GRAPHIFY_DIR=/pfad deploy/code/install-graphify.sh
set -euo pipefail

DIR="${GRAPHIFY_DIR:-/opt/blossom/graphify}"
# Ohne Passwortabfrage: im Auto-Deploy nie warten.
if [[ -t 0 ]]; then S=(sudo); else S=(sudo -n); fi
[[ "$(id -u)" == 0 ]] && S=()

echo "Installiere Graphify nach $DIR ..."
command -v python3 >/dev/null || { echo "python3 fehlt" >&2; exit 1; }
command -v git >/dev/null || { echo "git fehlt" >&2; exit 1; }

if [[ -x "$DIR/bin/graphify" ]]; then
    echo "graphify already installed: $DIR"
    exit 0
fi

echo "[1/4] Verzeichnis $DIR anlegen"
"${S[@]}" install -d -m 0755 "$(dirname "$DIR")"
echo "[2/4] Python-venv erstellen"
"${S[@]}" python3 -m venv "$DIR"
echo "[3/4] graphifyy per pip installieren (auf dem Pi 2 bis 5 Minuten, Ausgabe folgt)"
"${S[@]}" "$DIR/bin/pip" install --no-cache-dir --progress-bar off graphifyy
echo "[4/4] Rechte setzen und testen"
"${S[@]}" chmod -R a+rX "$DIR"
"$DIR/bin/graphify" --help >/dev/null
echo "graphify installed: $DIR/bin/graphify"
