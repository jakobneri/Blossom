#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
LOCAL_DIR="$ROOT_DIR/.blossom-local"
CONFIG_FILE="$LOCAL_DIR/config.toml"
TOKEN_FILE="$LOCAL_DIR/token"
PID_FILE="$LOCAL_DIR/blossomd.pid"
LOG_FILE="$LOCAL_DIR/blossomd.log"

PORT=8081
BIND_ADDR="127.0.0.1"
FORCE_SEED=0
NEW_TOKEN=0
BACKGROUND=0
NO_RUN=0

for arg in "$@"; do
  case "$arg" in
    --lan) BIND_ADDR="0.0.0.0" ;;
    --seed) FORCE_SEED=1 ;;
    --new-token) NEW_TOKEN=1 ;;
    --bg) BACKGROUND=1 ;;
    --no-run) NO_RUN=1 ;;
    -h|--help)
      cat <<'EOF'
Usage: ./ios/scripts/dev-local.sh [options]

Options:
  --lan        Bind 0.0.0.0:8081 (needed when testing from a physical iPhone on Wi-Fi)
  --seed       Seed sample notes and agent knowledge even if notes already exist
  --new-token  Mint and store a fresh local API token
  --bg         Run blossomd in the background (PID written to .blossom-local/blossomd.pid)
  --no-run     Prepare config, token, and seed data, then stop blossomd
  -h, --help   Show this help
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"

BLOSSOMD_BIN="$ROOT_DIR/target/debug/blossomd"
if [[ ! -x "$BLOSSOMD_BIN" ]]; then
  echo "Building blossomd..."
  if [[ ! -d "$ROOT_DIR/web/dist" ]]; then
    echo "Building web/dist first so 3D Graph and Stats WebViews work..."
    (cd "$ROOT_DIR/web" && npm ci && npm run build)
  fi
  (cd "$ROOT_DIR" && cargo build -p blossomd)
fi

mkdir -p "$LOCAL_DIR"
cat > "$CONFIG_FILE" <<EOF
[server]
listen = "${BIND_ADDR}:${PORT}"

[storage]
data_dir = "${LOCAL_DIR}"
EOF

if [[ "$NEW_TOKEN" -eq 1 || ! -s "$TOKEN_FILE" ]]; then
  echo "Minting local iOS API token..."
  TOKEN="$("$BLOSSOMD_BIN" --config "$CONFIG_FILE" token create \
    --name "ios-local" \
    --kind android \
    --scopes "notes:read,notes:write,knowledge:read,knowledge:write,admin")"
  printf '%s' "$TOKEN" > "$TOKEN_FILE"
  chmod 600 "$TOKEN_FILE"
else
  TOKEN="$(cat "$TOKEN_FILE")"
fi

if [[ -f "$PID_FILE" ]]; then
  OLD_PID="$(cat "$PID_FILE" || true)"
  if [[ -n "$OLD_PID" ]] && kill -0 "$OLD_PID" 2>/dev/null; then
    echo "Stopping existing local blossomd (PID $OLD_PID)..."
    kill "$OLD_PID" || true
    sleep 0.5
  fi
  rm -f "$PID_FILE"
fi

echo "Starting blossomd on http://${BIND_ADDR}:${PORT} ..."
"$BLOSSOMD_BIN" --config "$CONFIG_FILE" >"$LOG_FILE" 2>&1 &
SERVER_PID=$!
echo "$SERVER_PID" > "$PID_FILE"

cleanup_if_needed() {
  if [[ "$NO_RUN" -eq 1 || "$BACKGROUND" -eq 0 ]]; then
    if kill -0 "$SERVER_PID" 2>/dev/null; then
      kill "$SERVER_PID" 2>/dev/null || true
    fi
    rm -f "$PID_FILE"
  fi
}
trap cleanup_if_needed EXIT

HEALTH_URL="http://127.0.0.1:${PORT}/health"
for _ in $(seq 1 50); do
  if curl -fsS "$HEALTH_URL" >/dev/null 2>&1; then
    break
  fi
  if ! kill -0 "$SERVER_PID" 2>/dev/null; then
    echo "blossomd exited unexpectedly. Log:" >&2
    cat "$LOG_FILE" >&2
    exit 1
  fi
  sleep 0.2
done

if ! curl -fsS "$HEALTH_URL" >/dev/null 2>&1; then
  echo "Timed out waiting for blossomd at $HEALTH_URL" >&2
  exit 1
fi

seed_data() {
  local base="http://127.0.0.1:${PORT}/api/v1"
  python3 - "$base" "$TOKEN" "$FORCE_SEED" <<'PY'
import json
import sys
import urllib.error
import urllib.request

base, token, force_seed = sys.argv[1], sys.argv[2], sys.argv[3] == "1"

def req(method, path, payload=None):
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    headers = {
        "Authorization": f"Bearer {token}",
        "Accept": "application/json",
    }
    if data is not None:
        headers["Content-Type"] = "application/json"
    r = urllib.request.Request(f"{base}{path}", data=data, headers=headers, method=method)
    with urllib.request.urlopen(r, timeout=10) as resp:
        raw = resp.read().decode("utf-8")
        return json.loads(raw) if raw else None

listing = req("GET", "/folders/list?path=")
has_content = bool(listing.get("folders") or listing.get("notes"))
if has_content and not force_seed:
    print("Local database already contains data (pass --seed to add sample items anyway).")
    sys.exit(0)

notes = [
    {
        "title": "Welcome to Blossom",
        "path": "Inbox/",
        "tags": ["blossom", "ios", "quickstart"],
        "body_md": """# Welcome to Blossom

Blossom stores **human notes** and **agent knowledge** in one self-hosted place.

## Try These Features
- Browse folders and tap `[[Blossom Architecture]]` to jump via Wikilink.
- Search `#ios` or keywords across notes and knowledge.
- Open the **Graph** tab to explore the 3D Nebula view.
- Create a quick note offline and watch it sync automatically.

> Tip: Edit any note to test optimistic locking (`version`) and Markdown rendering.
""",
    },
    {
        "title": "iOS App Checklist",
        "path": "Inbox/",
        "tags": ["ios", "swiftui"],
        "body_md": """# iOS App Checklist

- [x] Connect to `http://127.0.0.1:8081` with API token
- [x] Render Markdown & tappable `[[Welcome to Blossom|Welcome Note]]`
- [ ] Capture a new note in Inbox
- [ ] Explore the 3D Graph in the **Graph** tab
""",
    },
    {
        "title": "Blossom Architecture",
        "path": "Projects/Blossom/",
        "tags": ["architecture", "rust", "blossom"],
        "body_md": """# Blossom Architecture

`blossomd` is a single Rust binary backed by SQLite (WAL), FTS5, and embedded web assets.

```bash
cargo run -p blossomd
```

See also [[iOS Client Design]] and [[Localhost Auth Setup]].
""",
    },
    {
        "title": "iOS Client Design",
        "path": "Projects/Blossom/",
        "tags": ["ios", "swiftui", "architecture"],
        "body_md": """# iOS Client Design

The iOS app mirrors Android's native + embedded hybrid design:

1. **Native SwiftUI** for Folders, Markdown Notes, Search, Agent Knowledge, and Offline Outbox.
2. **WKWebView Bridge** (`window.BlossomApp`) for the 3D Graph, Code Graphs, and Stats views.
3. **Keychain Storage** for OAuth 2.1 PKCE tokens and localhost API tokens.

Related: [[Blossom Architecture]] · [[Localhost Auth Setup]]
""",
    },
    {
        "title": "Localhost Auth Setup",
        "path": "Guides/",
        "tags": ["auth", "localhost", "ios"],
        "body_md": """# Localhost Auth Setup

For local testing without Google OAuth credentials, Blossom uses `blossomd token create`:

```bash
./ios/scripts/dev-local.sh
```

Both native REST requests and the embedded `WKWebView` authenticate with `Authorization: Bearer <token>`.

Back to [[Welcome to Blossom]].
""",
    },
    {
        "title": "Physical iPhone Testing",
        "path": "Guides/",
        "tags": ["ios", "lan"],
        "body_md": """# Physical iPhone Testing

To test from a real iPhone on the same Wi-Fi network:

1. Start the server with `./ios/scripts/dev-local.sh --lan`
2. Enter `http://<your-mac-ip>:8081` in the iOS app
3. Paste the printed Bearer token and tap **Connect**
""",
    },
    {
        "title": "Spaced Knowledge Reading",
        "path": "Reading/",
        "tags": ["memory", "agents"],
        "body_md": """# Spaced Knowledge Reading

Notes are curated for humans, while atomic facts live in **Knowledge** for AI agents.

Check the **Knowledge** tab or link back to [[Blossom Architecture]].
""",
    },
]

for n in notes:
    try:
        req("POST", "/notes", n)
    except urllib.error.HTTPError as e:
        if e.code != 409:
            raise

knowledge_items = [
    {
        "kind": "fact",
        "scope": "blossom/ios",
        "content": "The Blossom iOS app connects to /api/v1 using Bearer authentication and embeds /graph, /stats, /settings, and /code/:id via WKWebView.",
        "source_ref": "ios/README.md",
        "confidence": 0.98,
    },
    {
        "kind": "preference",
        "scope": "ui",
        "content": "Blossom uses a dark midnight surface (#0D0F15 and #232634) with rose accents (#F28DB2 and #FBD3E0), customizable via ui.colors.* settings.",
        "source_ref": "brand/README.md",
        "confidence": 0.95,
    },
    {
        "kind": "reference",
        "scope": "blossom/auth",
        "content": "Localhost development uses `blossomd token create`, while remote deployments support OAuth 2.1 Dynamic Client Registration + PKCE (S256).",
        "source_ref": "crates/blossomd/src/cli.rs",
        "confidence": 1.0,
    },
    {
        "kind": "summary",
        "scope": "blossom/offline",
        "content": "New notes created while offline receive a client-generated UUIDv7 and queue in OutboxStore until NWPathMonitor detects network connectivity.",
        "source_ref": "ios/Blossom/Core/OutboxStore.swift",
        "confidence": 0.96,
    },
]

for k in knowledge_items:
    try:
        req("POST", "/knowledge", k)
    except urllib.error.HTTPError as e:
        if e.code != 409:
            raise

print(f"Seeded {len(notes)} notes and {len(knowledge_items)} knowledge items.")
PY
}

seed_data

LAN_IP=""
if [[ "$BIND_ADDR" == "0.0.0.0" ]]; then
  LAN_IP="$(ipconfig getifaddr en0 2>/dev/null || ipconfig getifaddr en1 2>/dev/null || true)"
fi

echo ""
echo "============================================================"
echo "Blossom local server is ready!"
echo "  Simulator URL : http://127.0.0.1:${PORT}"
if [[ -n "$LAN_IP" ]]; then
  echo "  LAN / iPhone  : http://${LAN_IP}:${PORT}"
fi
echo "  Bearer Token  : ${TOKEN}"
echo "  Token File    : ${TOKEN_FILE}"
echo "  Log File      : ${LOG_FILE}"
echo "============================================================"
echo ""

if [[ "$NO_RUN" -eq 1 ]]; then
  echo "Stopping blossomd (--no-run)."
  exit 0
fi

if [[ "$BACKGROUND" -eq 1 ]]; then
  echo "Running blossomd in background (PID $SERVER_PID)."
  exit 0
fi

echo "Press Ctrl+C to stop blossomd."
wait "$SERVER_PID"
