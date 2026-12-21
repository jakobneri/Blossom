#!/usr/bin/env bash
# Spielt ein im Browser angefordertes Update ein (Einstellungen → Update oder Auto-Update).
# Wird von blossom-update.service (root) gestartet, sobald blossomd die Anforderungsdatei
# schreibt. Prüft den Tag, löscht die Datei und ruft update.sh als Deploy-Benutzer auf
# (Snapshot, Health-Check und Rollback wie beim normalen Update).
set -euo pipefail

req="${BLOSSOM_UPDATE_REQUEST:-/var/lib/blossom/update-request}"
user="${BLOSSOM_DEPLOY_USER:?BLOSSOM_DEPLOY_USER fehlt}"
repo="${BLOSSOM_REPO:?BLOSSOM_REPO fehlt}"

# Das Löschen der Datei löst die Path-Unit erneut aus: ohne Datei still beenden.
[[ -f "$req" ]] || exit 0
tag="$(head -c 64 "$req" | tr -d '[:space:]')"
rm -f "$req"
[[ "$tag" =~ ^server-v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "update-request: ungültiger Tag '$tag'" >&2; exit 1; }

home="$(getent passwd "$user" | cut -d: -f6)"
echo "update-request: aktualisiere auf $tag"
exec runuser -u "$user" -- env HOME="$home" PATH="$home/.cargo/bin:/usr/local/bin:/usr/bin:/bin" "$repo/deploy/update.sh" "$tag"
