#!/usr/bin/env bash
# Nächtliches Backup (Spec §16): konsistenter Snapshot per `blossomd snapshot` (VACUUM INTO),
# danach optional restic (clientseitig verschlüsselt, Ziel z. B. Google Drive via rclone).
# Läuft als Nutzer blossom über blossom-backup.timer.
#
#   blossom-backup.sh            Snapshot + Upload + Aufbewahrung
#   blossom-backup.sh verify     Repo prüfen und letzten Stand testweise wiederherstellen
#
# Ohne RESTIC_REPOSITORY bleiben nur die lokalen Snapshots (die letzten KEEP_LOCAL).
# Konfiguration in /etc/blossom/backup.env (0600), siehe backup.env.example.
set -euo pipefail

BIN="${BLOSSOM_BIN:-/usr/local/bin/blossomd}"
CONFIG="${BLOSSOM_CONFIG:-/etc/blossom/config.toml}"
SNAP_DIR="${BLOSSOM_SNAPSHOT_DIR:-/var/lib/blossom/snapshots}"
KEEP_LOCAL="${BLOSSOM_KEEP_LOCAL:-7}"
# Schlüsseldatei für die Tokens verknüpfter Instanzen (ADR 0030); liegt im Datenverzeichnis.
KEY_FILE="${BLOSSOM_REMOTE_KEY:-$(dirname "$SNAP_DIR")/remote.key}"
export RESTIC_CACHE_DIR="${RESTIC_CACHE_DIR:-$(dirname "$SNAP_DIR")/restic-cache}"

umask 077

repo_ready() {
    # Legt das Repository beim ersten Lauf an. Ohne Passwort bricht restic ab: kein Klartext-Repo.
    if ! restic cat config >/dev/null 2>&1; then
        echo "restic repository not found, initializing"
        restic init
    fi
}

verify() {
    [[ -n "${RESTIC_REPOSITORY:-}" ]] || { echo "RESTIC_REPOSITORY not set" >&2; exit 1; }
    restic check --read-data-subset=5%
    local tmp
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    restic dump --tag blossom --host blossom latest blossom.db > "$tmp/blossom.db"
    if [[ "$(head -c 15 "$tmp/blossom.db")" != "SQLite format 3" ]]; then
        echo "restore test FAILED: not a SQLite file" >&2
        exit 1
    fi
    echo "restore test ok ($(du -h "$tmp/blossom.db" | cut -f1))"
}

if [[ "${1:-}" == "verify" ]]; then
    verify
    exit 0
fi

mkdir -p "$SNAP_DIR"
snap="$SNAP_DIR/blossom-$(date +%Y%m%d-%H%M%S).db"
"$BIN" --config "$CONFIG" snapshot "$snap"
echo "snapshot $snap ($(du -h "$snap" | cut -f1))"

if [[ -n "${RESTIC_REPOSITORY:-}" ]]; then
    repo_ready
    # Nur die neueste Datei sichern; restic dedupliziert gegen frühere Stände.
    restic backup --tag blossom --host blossom --stdin-filename blossom.db --stdin < "$snap"
    restic forget --tag blossom --host blossom \
        --keep-daily 7 --keep-weekly 4 --keep-monthly 12 --prune
    # Der Schlüssel gehört mit ins (verschlüsselte) Backup, sonst sind die Tokens verknüpfter
    # Instanzen nach einer Wiederherstellung nicht lesbar. Eigener Tag, damit `latest` der DB bleibt.
    if [[ -f "$KEY_FILE" ]]; then
        restic backup --tag blossom-key --host blossom --stdin-filename remote.key --stdin < "$KEY_FILE"
        restic forget --tag blossom-key --host blossom --keep-last 5 --prune
    fi
    # Sonntags zusätzlich Stichprobe: Struktur prüfen und letzten Stand wiederherstellen.
    if [[ "$(date +%u)" == "7" ]]; then
        verify
    fi
else
    echo "RESTIC_REPOSITORY not set, keeping local snapshots only"
fi

# Lokale Snapshots begrenzen.
ls -1t "$SNAP_DIR"/blossom-*.db 2>/dev/null | tail -n +"$((KEEP_LOCAL + 1))" | xargs -r rm -f
