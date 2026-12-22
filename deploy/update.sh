#!/usr/bin/env bash
# Rollt einen Stand aus dem Repo auf diesem Server aus, mit Snapshot und automatischem Rollback.
#
#   deploy/update.sh [REF]        bauen + ausrollen (REF: Branch oder Tag, Default main)
#   deploy/update.sh --rollback   letztes Binary und letzten Snapshot wiederherstellen
#   deploy/update.sh --status     Version, Dienststatus, Health
#   deploy/update.sh --snapshot-only   nur den Snapshot (mit Prüfung) anlegen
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
CHECK_DIR=""
trap 'rm -f "$BLOSSOM_UPDATE_COPY"; [[ -z "$CHECK_DIR" ]] || rm -rf "$CHECK_DIR"' EXIT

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

# Prüft einen Snapshot ohne zusätzliche Werkzeuge vorauszusetzen. Bevorzugt eine echte
# SQLite-Integritätsprüfung (sqlite3 oder python3, falls vorhanden); sonst Dateikopf und
# Dateigröße (Magic, Seitengröße mal Seitenzahl). Gibt bei Fehler den Grund aus.
verify_snapshot() {
    local snap="$1" size copy
    # Der Snapshot liegt im Verzeichnis von blossom (0750). Der Deploy-User darf per sudo nur
    # bestimmte Befehle: Größe über `ls`, Prüfung auf einer Kopie, die per `install` dem
    # Deploy-User gehört, in einem privaten Ordner (0700, Datei 0600, siehe CHECK_DIR).
    read -r _ _ _ _ size _ < <(sudo ls -ln "$snap" 2>/dev/null) || true
    [[ "${size:-0}" -gt 0 ]] || { echo "snapshot is missing or empty"; return 1; }
    copy="$CHECK_DIR/snapshot-copy.db"
    if ! sudo install -m 0600 -o "$(id -u)" -g "$(id -g)" "$snap" "$copy" 2>/dev/null; then
        # Ohne Kopie keine Integritätsprüfung; Größe stimmt, also nicht blockieren, aber melden.
        log "Warning: snapshot copy for the integrity check not permitted, only size checked ($size bytes)" >&2
        return 0
    fi
    verify_copy "$copy" "$size" || { rm -f "$copy" "$copy-wal" "$copy-shm"; return 1; }
    rm -f "$copy" "$copy-wal" "$copy-shm"
}

# Prüft die lesbare Kopie. Bevorzugt eine echte SQLite-Integritätsprüfung (sqlite3 oder python3),
# sonst Dateikopf und Dateigröße (Magic, Seitengröße mal Seitenzahl).
verify_copy() {
    local f="$1" size="$2" hdr ps pc out
    # Bevorzugt das frisch gebaute blossomd: gleiche SQLite wie der Server (STRICT, sqlite-vec),
    # unabhängig vom sqlite3 auf dem Host. Ein Fehlschlag ist ein echtes Ergebnis, kein Rückfall.
    if [[ -n "${VERIFY_BIN:-}" && -x "$VERIFY_BIN" ]]; then
        out="$("$VERIFY_BIN" verify "$f" 2>&1)" \
            || { echo "blossomd verify failed: $(printf '%s' "$out" | head -c 600 | tr '\n' ' ')"; return 1; }
        return 0
    fi
    if command -v sqlite3 >/dev/null; then
        out="$(sqlite3 "$f" 'PRAGMA integrity_check;' 2>&1)"
        [[ "$out" == ok ]] \
            || { echo "sqlite3 $(sqlite3 --version | cut -d' ' -f1) integrity_check failed: $(printf '%s' "$out" | head -c 600 | tr '\n' ' ')"; return 1; }
        return 0
    fi
    if command -v python3 >/dev/null; then
        [[ "$(python3 -I -c 'import sqlite3,sys; print(sqlite3.connect("file:"+sys.argv[1]+"?immutable=1",uri=True).execute("PRAGMA integrity_check").fetchone()[0])' "$f" 2>&1)" == ok ]] \
            || { echo "python integrity_check failed"; return 1; }
        return 0
    fi
    # Nur Coreutils: Kopf (100 Byte) lesen.
    hdr="$(head -c 100 "$f" | od -An -v -tu1 | tr -s ' \n' ' ')"
    # Bytes 0-15 = "SQLite format 3\0", 16-17 Seitengröße, 28-31 Seitenzahl (big endian).
    # shellcheck disable=SC2206
    local b=($hdr)
    [[ "${b[*]:0:16}" == "83 81 76 105 116 101 32 102 111 114 109 97 116 32 51 0" ]] \
        || { echo "snapshot is not a SQLite file"; return 1; }
    ps=$(( b[16] * 256 + b[17] )); [[ $ps -eq 1 ]] && ps=65536
    pc=$(( ((b[28] * 256 + b[29]) * 256 + b[30]) * 256 + b[31] ))
    [[ $pc -gt 0 && $(( ps * pc )) -eq "$size" ]] \
        || { echo "snapshot size $size does not match header ($ps x $pc)"; return 1; }
}

# Sichert die Datenbank mit dem ALTEN Binary (Schema bleibt unverändert, Migrationen laufen erst
# nach dem Tausch) und bricht ab, wenn der Snapshot fehlt, leer oder defekt ist. Nur bei einer
# Erstinstallation (kein Binary installiert) gibt es nichts zu sichern.
# Datenverzeichnis gehört blossom (0750): Existenz per sudo prüfen.
take_snapshot() {
    local ts snap why ok
    sudo install -d -o blossom -g blossom -m 0750 "$BACKUPS"
    if [[ ! -x "$BIN" ]]; then
        log "No installed binary: first install, no snapshot needed"
        return 0
    fi
    if ! sudo ls "$DB" >/dev/null 2>&1; then
        if [[ "${BLOSSOM_ALLOW_NO_DB:-}" == 1 ]]; then
            log "No database at $DB (BLOSSOM_ALLOW_NO_DB=1), skipping snapshot"
            sudo cp -p "$BIN" "$BIN.prev"
            return 0
        fi
        die "binary is installed but no database found at $DB: refusing to deploy without a snapshot (set BLOSSOM_DB to the real path, or BLOSSOM_ALLOW_NO_DB=1 if the server never ran)"
    fi
    CHECK_DIR="$(mktemp -d)" # 0700, wird beim Beenden gelöscht
    ts="$(date +%Y%m%d-%H%M%S)"
    snap="$BACKUPS/pre-$ts.db"
    log "Snapshot $snap"
    if ! sudo -u blossom "$BIN" --config "$CONFIG" snapshot "$snap"; then
        sudo rm -f "$snap"
        die "snapshot failed: refusing to deploy"
    fi
    why="$(verify_snapshot "$snap")" && ok=1 || ok=0
    sudo rm -f "$snap-wal" "$snap-shm" # Prüfung kann Nebendateien anlegen
    if [[ $ok != 1 ]]; then
        sudo rm -f "$snap"
        die "snapshot check failed ($why): refusing to deploy"
    fi
    log "Snapshot verified"
    sudo cp -p "$BIN" "$BIN.prev"
}

deploy() {
    local ref="$1" new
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
    VERIFY_BIN="$new"

    if [[ -x "$BIN" ]] && cmp -s "$new" "$BIN"; then
        log "Binary unchanged, nothing to deploy"
        status
        return
    fi

    take_snapshot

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
    --snapshot-only) lock; take_snapshot ;; # Test und manueller Snapshot ohne Deploy
    -h|--help) sed -n '2,9p' "$BLOSSOM_UPDATE_COPY" ;;
    -*) die "unknown option $1" ;;
    *) deploy "${1:-main}" ;;
esac
