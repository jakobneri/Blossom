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

command -v python3 >/dev/null || { echo "python3 fehlt" >&2; exit 1; }
command -v git >/dev/null || { echo "git fehlt" >&2; exit 1; }

if [[ -x "$DIR/bin/graphify" ]]; then
    echo "graphify already installed: $DIR"
    exit 0
fi

"${S[@]}" install -d -m 0755 "$(dirname "$DIR")"
"${S[@]}" python3 -m venv "$DIR"
"${S[@]}" "$DIR/bin/pip" install --quiet --no-cache-dir graphifyy
"${S[@]}" chmod -R a+rX "$DIR"
"$DIR/bin/graphify" --help >/dev/null
echo "graphify installed: $DIR/bin/graphify"
