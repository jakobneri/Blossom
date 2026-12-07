#!/usr/bin/env bash
# Nächtliches Backup (Spec §16): konsistenter Snapshot per `blossomd snapshot` (VACUUM INTO),
# danach optional restic. Läuft als Nutzer blossom über blossom-backup.timer.
#
# Ohne RESTIC_REPOSITORY bleiben nur die lokalen Snapshots (die letzten KEEP_LOCAL).
# Mit restic: RESTIC_REPOSITORY und RESTIC_PASSWORD_FILE in /etc/blossom/backup.env (0600),
# z. B. sftp:backup@nas:/volume1/backup/blossom oder rest:https://nas:8000/blossom.
set -euo pipefail

BIN="${BLOSSOM_BIN:-/usr/local/bin/blossomd}"
CONFIG="${BLOSSOM_CONFIG:-/etc/blossom/config.toml}"
SNAP_DIR="${BLOSSOM_SNAPSHOT_DIR:-/var/lib/blossom/snapshots}"
KEEP_LOCAL="${BLOSSOM_KEEP_LOCAL:-7}"

umask 077
mkdir -p "$SNAP_DIR"
snap="$SNAP_DIR/blossom-$(date +%Y%m%d-%H%M%S).db"
"$BIN" --config "$CONFIG" snapshot "$snap"
echo "snapshot $snap ($(du -h "$snap" | cut -f1))"

if [[ -n "${RESTIC_REPOSITORY:-}" ]]; then
    # Nur die neueste Datei sichern; restic dedupliziert gegen frühere Stände.
    restic backup --tag blossom --host blossom --stdin-filename blossom.db --stdin < "$snap"
    restic forget --tag blossom --host blossom \
        --keep-daily 7 --keep-weekly 4 --keep-monthly 12 --prune
else
    echo "RESTIC_REPOSITORY not set, keeping local snapshots only"
fi

# Lokale Snapshots begrenzen.
ls -1t "$SNAP_DIR"/blossom-*.db 2>/dev/null | tail -n +"$((KEEP_LOCAL + 1))" | xargs -r rm -f
