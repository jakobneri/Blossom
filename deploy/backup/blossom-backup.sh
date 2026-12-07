#!/usr/bin/env bash
# Nächtliches Backup (Spec §16). Entwurf, wird in M1/M6 fertiggestellt.
# Erwartet RESTIC_REPOSITORY und RESTIC_PASSWORD_FILE in der Umgebung.
set -euo pipefail

DB=/var/lib/blossom/blossom.db
SNAP_DIR=/var/lib/blossom/snapshots
SNAP="$SNAP_DIR/blossom-$(date +%F).db"

mkdir -p "$SNAP_DIR"
sqlite3 "$DB" "VACUUM INTO '$SNAP'"
restic backup --tag blossom "$SNAP"
restic forget --tag blossom --keep-daily 7 --keep-weekly 4 --keep-monthly 12 --prune
find "$SNAP_DIR" -name 'blossom-*.db' -mtime +2 -delete
