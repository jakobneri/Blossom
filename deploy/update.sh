#!/usr/bin/env bash
# Rollt einen Stand aus dem Repo auf diesem Server aus, mit Snapshot und automatischem Rollback.
#
#   deploy/update.sh [REF]        bauen + ausrollen (REF: Branch oder Tag, Default main)
#   deploy/update.sh --rollback   letztes Binary und letzten Snapshot wiederherstellen
#   deploy/update.sh --status     Version, Dienststatus, Health
#
# Annahmen wie in deploy/README.md; abweichende Pfade über Umgebungsvariablen.
set -Eeuo pipefail

REPO="${BLOSSOM_REPO:-$(cd "$(dirname "$0")/.." && pwd)}"
CONFIG="${BLOSSOM_CONFIG:-/etc/blossom/config.toml}"
BIN="${BLOSSOM_BIN:-/usr/local/bin/blossomd}"
DB="${BLOSSOM_DB:-/var/lib/blossom/blossom.db}"
BACKUPS="${BLOSSOM_BACKUPS:-/var/lib/blossom/deploy-backups}"
# Health-URL aus server.listen in der Config (Default wie in blossomd: 127.0.0.1:8081).
listen_from_config() {
    sed -n 's/^[[:space:]]*listen[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$CONFIG" 2>/dev/null | head -n1
}
LISTEN="$(listen_from_config || true)"
LISTEN="${LISTEN:-127.0.0.1:8081}"
LISTEN="${LISTEN/0.0.0.0/127.0.0.1}"
HEALTH_URL="${BLOSSOM_HEALTH_URL:-http://$LISTEN/health}"
KEEP="${BLOSSOM_KEEP_SNAPSHOTS:-5}"

# git checkout kann dieses Skript während des Laufs ersetzen; bash liest Skripte stückweise.
# Deshalb aus einer temporären Kopie weiterlaufen.
if [[ -z "${BLOSSOM_UPDATE_COPY:-}" ]]; then
    tmp="$(mktemp)"
    cp "$0" "$tmp"
    BLOSSOM_UPDATE_COPY="$tmp" BLOSSOM_REPO="$REPO" exec bash "$tmp" "$@"
fi
trap 'rm -f "$BLOSSOM_UPDATE_COPY"' EXIT

log() { printf '\033[1m==> %s\033[0m\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
# Unerwartete Fehler mit Zeile und Befehl melden (sonst endet ein Lauf im CI stumm).
trap 'printf "ERROR: line %s: %s (exit %s)\n" "$LINENO" "$BASH_COMMAND" "$?" >&2' ERR
# Ohne Terminal (Auto-Deploy) nie auf ein Passwort warten, sondern sofort mit Meldung scheitern.
if [[ -t 0 ]]; then sudo() { command sudo "$@"; }; else sudo() { command sudo -n "$@"; }; fi

# Nie zwei Deploys gleichzeitig (manuell und Auto-Deploy teilen sich den Klon).
locked=""
lock() {
    [[ -n "$locked" ]] && return
    exec 9>"${BLOSSOM_LOCK:-/tmp/blossom-update.lock}"
    flock -w 3600 9 || die "another update.sh is still running"
    locked=1
}

# Deploy-Snapshots, neueste zuerst. Das Verzeichnis gehört blossom (0750): Ein Glob
# würde in der Shell des Deploy-Users nicht aufgelöst, daher das Verzeichnis per sudo listen.
snapshots() {
    sudo ls -1t "$BACKUPS" 2>/dev/null | grep -E '^pre-.*\.db$' | sed "s|^|$BACKUPS/|" || true
}

healthy() {
    local i
    for i in $(seq 1 20); do
        if curl -fsS --max-time 2 "$HEALTH_URL" 2>/dev/null | grep -q '"status":"ok"'; then
            return 0
        fi
        sleep 0.5
    done
    return 1
}

status() {
    "$BIN" --version || true
    systemctl is-active blossomd || true
    curl -fsS --max-time 2 "$HEALTH_URL" && echo || echo "health check failed"
}

rollback() {
    local snap
    lock
    snap="$(snapshots | head -n1 || true)"
    [[ -f "$BIN.prev" ]] || die "no previous binary at $BIN.prev"
    log "Rolling back to $("$BIN.prev" --version)${snap:+ and $snap}"
    sudo systemctl stop blossomd
    sudo install -m 0755 "$BIN.prev" "$BIN"
    if [[ -n "$snap" ]]; then
        sudo install -o blossom -g blossom -m 0640 "$snap" "$DB"
        sudo rm -f "$DB-wal" "$DB-shm"
    fi
    sudo systemctl start blossomd
    healthy || die "still unhealthy after rollback, check: journalctl -u blossomd -b"
    log "Rollback done"
    status
}

deploy() {
    local ref="$1" new ts snap
    lock
    log "Fetching $ref"
    git -C "$REPO" fetch --tags origin
    if git -C "$REPO" rev-parse -q --verify "refs/remotes/origin/$ref" >/dev/null; then
        # Branch lokal auf den Remote-Stand setzen statt detached, damit ein späteres
        # `git pull` im Klon weiter funktioniert. Der Deploy-Klon trägt keine eigenen Commits.
        git -C "$REPO" checkout -q -B "$ref" "origin/$ref"
    else
        # Tag oder Commit: bewusst detached.
        git -C "$REPO" checkout -q --detach "$ref"
    fi
    log "Building $(git -C "$REPO" log --oneline -1)"
    # Webapp wird ins Binary eingebettet; Node nur zum Bauen. Ohne npm läuft
    # blossomd ohne Weboberfläche (API, MCP und OAuth funktionieren trotzdem).
    if command -v npm >/dev/null; then
        (cd "$REPO/web" && npm ci --no-audit --no-fund && npm run build)
    else
        log "npm not found: building without web app (install Node.js 22+ for the UI)"
        rm -rf "$REPO/web/dist"
    fi
    (cd "$REPO" && cargo build --release --locked -p blossomd)
    new="$REPO/target/release/blossomd"
    "$new" --version

    if [[ -x "$BIN" ]] && cmp -s "$new" "$BIN"; then
        log "Binary unchanged, nothing to deploy"
        status
        return
    fi

    ts="$(date +%Y%m%d-%H%M%S)"
    snap="$BACKUPS/pre-$ts.db"
    sudo install -d -o blossom -g blossom -m 0750 "$BACKUPS"
    # Datenverzeichnis gehört blossom (0750): Existenz per sudo prüfen, sonst fehlt der Snapshot.
    if [[ -x "$BIN" ]] && sudo ls "$DB" >/dev/null 2>&1; then
        # Mit dem ALTEN Binary: Schema bleibt unverändert, Migrationen laufen erst nach dem Tausch.
        log "Snapshot $snap"
        sudo -u blossom "$BIN" --config "$CONFIG" snapshot "$snap"
        sudo cp -p "$BIN" "$BIN.prev"
    fi

    # Graphify für den Code-Import (ADR 0019); ein Fehler hier bricht den Deploy nicht ab.
    "$REPO/deploy/code/install-graphify.sh" || log "graphify install skipped (see deploy/README.md, Code-Graphen)"

    # restic + rclone für das Browser-Backup (Einstellungen → Backup); Fehler bricht nichts ab.
    if ! command -v restic >/dev/null || ! command -v rclone >/dev/null; then
        sudo apt-get install -y restic rclone >/dev/null 2>&1 || log "restic/rclone install skipped (sudo apt install restic rclone)"
    fi

    log "Installing and restarting"
    sudo install -m 0755 "$new" "$BIN"
    sudo systemctl restart blossomd
    if ! healthy; then
        echo "New version is unhealthy. Last log lines:" >&2
        sudo journalctl -u blossomd -b -n 30 --no-pager >&2 || true
        rollback
        die "deploy of $ref failed, rolled back"
    fi

    # Alte Snapshots aufräumen.
    snapshots | tail -n +"$((KEEP + 1))" | xargs -r sudo -n rm -f
    log "Deployed $ref"
    status
}

case "${1:-main}" in
    --rollback) rollback ;;
    --status) status ;;
    -h|--help) sed -n '2,8p' "$BLOSSOM_UPDATE_COPY" ;;
    -*) die "unknown option $1" ;;
    *) deploy "${1:-main}" ;;
esac
