#!/usr/bin/env bash
# Interaktive Ersteinrichtung für Docker: fragt das Nötigste, schreibt .env, startet Blossom.
#   ./deploy/docker/setup.sh
set -euo pipefail
cd "$(dirname "$0")/../.."

command -v docker >/dev/null || { echo "Docker fehlt: https://docs.docker.com/engine/install/" >&2; exit 1; }
docker compose version >/dev/null 2>&1 || { echo "Docker Compose v2 fehlt" >&2; exit 1; }
if [[ -f .env ]]; then
  read -r -p ".env existiert schon. Überschreiben? [j/N] " a
  [[ "$a" =~ ^[jJyY]$ ]] || { echo "Abgebrochen."; exit 0; }
fi

read -r -p "Admin-E-Mail für Google-Login (leer = Ersteinrichtung im Browser): " email
read -r -p "Öffentliche URL (z. B. https://blossom.example.com, leer = lokal): " url
read -r -p "Google-OAuth Client-ID (leer = später): " gid
gsecret=""
[[ -n "$gid" ]] && read -r -s -p "Google-OAuth Client-Secret: " gsecret && echo
read -r -p "Embedding-Modell laden (~120 MB, für semantische Suche)? [J/n] " m
fetch=1; [[ "$m" =~ ^[nN]$ ]] && fetch=0

read -r -p "Updates per Knopfdruck im Browser (startet einen Updater mit Docker-Socket-Zugriff)? [j/N] " u
token=""
if [[ "$u" =~ ^[jJyY]$ ]]; then
  token="$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
fi

umask 077
cat > .env <<ENV
BLOSSOM_ADMIN_EMAIL=$email
${url:+BLOSSOM_PUBLIC_URL=$url}
GOOGLE_CLIENT_ID=$gid
GOOGLE_CLIENT_SECRET=$gsecret
BLOSSOM_FETCH_MODEL=$fetch
${token:+BLOSSOM_UPDATER_URL=http://updater:8080}
${token:+BLOSSOM_UPDATER_TOKEN=$token}
${token:+COMPOSE_FILE=docker-compose.yml:deploy/docker/updater.compose.yml}
ENV

docker compose up -d
echo
echo "Blossom läuft auf http://127.0.0.1:${BLOSSOM_PORT:-8081}"
echo "Prüfen:     curl -s http://127.0.0.1:8081/health"
echo "API-Token:  docker compose exec -u blossom blossom blossomd --config /data/config.toml token create --name agent"
echo "Update:     Einstellungen → Update im Browser (oder: docker compose pull && docker compose up -d)"
echo "Backup:     docker compose exec -u blossom blossom blossomd --config /data/config.toml snapshot /data/snapshots/manual.db"
