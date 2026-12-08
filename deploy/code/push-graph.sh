#!/usr/bin/env bash
# Parst ein lokales Repository mit Graphify (nur AST, ohne LLM) und lädt
# graphify-out/graph.json nach Blossom hoch (ADR 0010).
#
#   BLOSSOM_TOKEN=bls_... BLOSSOM_URL=https://blossom.example.com \
#       deploy/code/push-graph.sh <repo-dir> [--name X] [--project Blossom] [--repo-url URL]
#
# Umgebungsvariablen:
#   BLOSSOM_TOKEN   Pflicht: Bearer-Token mit Scope notes:write
#   BLOSSOM_URL     Basis-URL von blossomd (Default: http://127.0.0.1:8081)
set -euo pipefail

usage() {
    cat <<'EOF'
Verwendung: push-graph.sh <repo-dir> [--name NAME] [--project PROJEKT] [--repo-url URL]

Optionen:
  --name NAME        Name des Code-Graphen (Default: Verzeichnisname von <repo-dir>)
  --project PROJEKT  Optionale Projekt-Entität für die about-Kante (z. B. Blossom)
  --repo-url URL     Optionale Repository-URL (z. B. https://github.com/...)
  -h, --help         Hilfe anzeigen

Umgebung:
  BLOSSOM_TOKEN      Pflicht: API-Token mit Scope notes:write
  BLOSSOM_URL        Ziel-URL (Default: http://127.0.0.1:8081)
EOF
}

die() { printf 'Fehler: %s\n' "$*" >&2; exit 1; }

urlencode() {
    local s="$1" i c out=""
    local LC_ALL=C
    for ((i = 0; i < ${#s}; i++)); do
        c="${s:i:1}"
        case "$c" in
            [a-zA-Z0-9.~_-]) out+="$c" ;;
            *) printf -v out '%s%%%02X' "$out" "'$c" ;;
        esac
    done
    printf '%s' "$out"
}

REPO_DIR=""
NAME=""
PROJECT=""
REPO_URL=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --name)
            [[ $# -ge 2 ]] || die "--name erwartet einen Wert"
            NAME="$2"
            shift 2
            ;;
        --project)
            [[ $# -ge 2 ]] || die "--project erwartet einen Wert"
            PROJECT="$2"
            shift 2
            ;;
        --repo-url)
            [[ $# -ge 2 ]] || die "--repo-url erwartet einen Wert"
            REPO_URL="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        -*)
            die "Unbekannte Option: $1"
            ;;
        *)
            [[ -z "$REPO_DIR" ]] || die "Mehr als ein Verzeichnis angegeben: $1"
            REPO_DIR="$1"
            shift
            ;;
    esac
done

[[ -n "$REPO_DIR" ]] || { usage >&2; exit 1; }
[[ -d "$REPO_DIR" ]] || die "Verzeichnis existiert nicht: $REPO_DIR"
[[ -n "${BLOSSOM_TOKEN:-}" ]] || die "BLOSSOM_TOKEN ist nicht gesetzt"

REPO_DIR="$(cd "$REPO_DIR" && pwd)"
NAME="${NAME:-$(basename "$REPO_DIR")}"
BASE_URL="${BLOSSOM_URL:-http://127.0.0.1:8081}"
BASE_URL="${BASE_URL%/}"

BUILT_AT_COMMIT=""
if command -v graphify >/dev/null 2>&1; then
    (cd "$REPO_DIR" && GRAPHIFY_BACKEND=none graphify .)
    if command -v git >/dev/null 2>&1; then
        BUILT_AT_COMMIT="$(git -C "$REPO_DIR" rev-parse --short HEAD 2>/dev/null || true)"
    fi
fi

GRAPH_JSON="$REPO_DIR/graphify-out/graph.json"
[[ -f "$GRAPH_JSON" ]] || die "Datei nicht gefunden: $GRAPH_JSON (graphify installieren oder graph.json vorab erzeugen)"

QUERY="name=$(urlencode "$NAME")"
if [[ -n "$PROJECT" ]]; then
    QUERY+="&project=$(urlencode "$PROJECT")"
fi
if [[ -n "$REPO_URL" ]]; then
    QUERY+="&repo_url=$(urlencode "$REPO_URL")"
fi
if [[ -n "$BUILT_AT_COMMIT" ]]; then
    QUERY+="&built_at_commit=$(urlencode "$BUILT_AT_COMMIT")"
fi

URL="${BASE_URL}/api/v1/code-graphs?${QUERY}"

curl -fsS -X POST \
    -H "Authorization: Bearer ${BLOSSOM_TOKEN}" \
    -H "Content-Type: application/json" \
    --data-binary "@${GRAPH_JSON}" \
    "$URL"
echo
