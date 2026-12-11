#!/usr/bin/env bash
# Einmalige Einrichtung des verschlüsselten Google-Drive-Backups auf dem Pi (als root/sudo).
# Autorisierung per Browser auf dem eigenen Rechner (rclone authorize), kein Browser auf dem Pi nötig.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "bitte mit sudo starten" >&2; exit 1; }

command -v restic >/dev/null || apt-get install -y restic
command -v rclone >/dev/null || apt-get install -y rclone

ETC=/etc/blossom
if [[ ! -f $ETC/restic-password ]]; then
    read -r -s -p "Neues restic-Passwort (ohne Passwort ist das Backup unlesbar, sicher aufbewahren!): " pw; echo
    read -r -s -p "Wiederholen: " pw2; echo
    [[ -n $pw && $pw == "$pw2" && ${#pw} -ge 12 ]] || { echo "leer, ungleich oder < 12 Zeichen" >&2; exit 1; }
    install -o blossom -g blossom -m 0600 /dev/null $ETC/restic-password
    printf '%s' "$pw" > $ETC/restic-password
fi

if [[ ! -f /var/lib/blossom/rclone.conf ]]; then
    echo
    echo "Auf deinem Rechner (mit Browser) ausführen:  rclone authorize \"drive\" \"\" \"\" --drive-scope drive.file"
    echo "Dann den ausgegebenen JSON-Token (die Zeile {\"access_token\":...}) hier einfügen."
    read -r -p "Token: " token
    install -o blossom -g blossom -m 0600 /dev/null /var/lib/blossom/rclone.conf
    cat > /var/lib/blossom/rclone.conf <<CONF
[gdrive]
type = drive
scope = drive.file
token = $token
CONF
fi

if [[ ! -f $ETC/backup.env ]]; then
    install -o blossom -g blossom -m 0600 /dev/null $ETC/backup.env
    cat > $ETC/backup.env <<'CONF'
RESTIC_REPOSITORY=rclone:gdrive:blossom-backup
RESTIC_PASSWORD_FILE=/etc/blossom/restic-password
RCLONE_CONFIG=/var/lib/blossom/rclone.conf
CONF
fi

install -d -m 0755 /usr/local/lib/blossom
install -m 0755 "$(dirname "$0")/blossom-backup.sh" /usr/local/lib/blossom/
systemctl daemon-reload
systemctl start blossom-backup.service
journalctl -u blossom-backup -n 20 --no-pager
echo "Fertig. Prüfen: sudo -u blossom /usr/local/lib/blossom/blossom-backup.sh verify"
