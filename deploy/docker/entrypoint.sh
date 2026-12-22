#!/bin/sh
# Ohne BLOSSOM_ADMIN_EMAIL startet Blossom im Browser-Setup (Token im Log).
# Erzeugt /data/config.toml und /data/secrets.toml aus Umgebungsvariablen (nur wenn
# die Dateien fehlen; danach gewinnen deine Änderungen), holt optional das
# Embedding-Modell und startet blossomd ohne Root-Rechte.
set -eu
D=${BLOSSOM_DATA:-/data}
Q='"'
chown blossom:blossom "$D" 2>/dev/null || true
# Ordner für `blossomd snapshot /data/snapshots/...` (setup.sh gibt den Befehl aus); fehlt er, scheitert der Snapshot.
install -d -o blossom -g blossom -m 0750 "$D/snapshots" 2>/dev/null || true

if [ ! -f "$D/config.toml" ]; then
  cat > "$D/config.toml" <<CFG
[server]
listen = "0.0.0.0:8081"
${BLOSSOM_PUBLIC_URL:+public_url = $Q$BLOSSOM_PUBLIC_URL$Q}
${BLOSSOM_CLIENT_IP_HEADER:+client_ip_header = $Q$BLOSSOM_CLIENT_IP_HEADER$Q}

[storage]
data_dir = "$D"

[auth]
secrets_file = "$D/secrets.toml"
allowed_google_accounts = [${BLOSSOM_ADMIN_EMAIL:+$Q$BLOSSOM_ADMIN_EMAIL$Q}]

[embed]
model = "multilingual-e5-small-int8"
model_dir = "$D/models"
unload_after_idle_secs = 600
threads = 2

[code]
enabled = $( [ -x /opt/blossom/graphify/bin/graphify ] && echo true || echo false )

[backup]
snapshot_dir = "$D/snapshots"
CFG
  chown blossom:blossom "$D/config.toml"
  echo "entrypoint: $D/config.toml erzeugt"
fi

if [ ! -f "$D/secrets.toml" ]; then
  umask 077
  cat > "$D/secrets.toml" <<SEC
google_client_id = "${GOOGLE_CLIENT_ID:-}"
google_client_secret = "${GOOGLE_CLIENT_SECRET:-}"
${BLOSSOM_GITHUB_TOKEN:+github_token = $Q$BLOSSOM_GITHUB_TOKEN$Q}
SEC
  chown blossom:blossom "$D/secrets.toml"
  echo "entrypoint: $D/secrets.toml erzeugt"
fi

if [ "${BLOSSOM_FETCH_MODEL:-1}" = "1" ] && [ ! -f "$D/models/model.onnx" ]; then
  echo "entrypoint: lade Embedding-Modell (einmalig, ~120 MB)"
  gosu blossom blossom-fetch-model "$D/models" || echo "entrypoint: Modell-Download fehlgeschlagen, nur Volltextsuche aktiv" >&2
fi

exec gosu blossom "$@"
