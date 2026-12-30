# Blossom mit Docker

Der einfachste Weg zum eigenen Blossom: ein Container (`blossomd` mit eingebetteter Webapp), ein Volume für alle Daten. Das Image ist Multi-Arch (linux/amd64 und linux/arm64) und läuft damit auf Linux, Docker Desktop unter Windows und macOS sowie auf dem Pi. Die systemd-Variante bleibt unter `deploy/README.md` erhalten (ADR 0002, Ein-Binary-Prinzip bleibt: das Image enthält nur dieses Binary).

## Schnellstart (Browser-Setup)

```bash
docker run -d --name blossom -p 127.0.0.1:8081:8081 -v blossom-data:/data ghcr.io/jakobneri/blossom:latest
docker logs blossom | grep "setup required"     # Setup-URL und Einmal-Token
```

`http://127.0.0.1:8081/setup` öffnen, Token eingeben, ersten Admin anlegen (E-Mail und Passwort). Wählst du Google, führt dich der Wizard durch die Einrichtung und startet den Server danach selbst neu (Container-Restart-Policy nicht nötig). Mehr braucht es nicht; `docker compose up -d` ohne `.env` funktioniert genauso (Docker Compose ab 2.24).

## Schnellstart per Skript

```bash
git clone https://github.com/jakobneri/Blossom && cd Blossom
./deploy/docker/setup.sh
```

Das Skript fragt E-Mail, öffentliche URL und (optional) Google-OAuth-Daten, schreibt `.env` und startet `docker compose up -d`. Beim ersten Start wird das Embedding-Modell geladen (~120 MB, `BLOSSOM_FETCH_MODEL=0` schaltet das ab).

Ohne Skript: eine `.env` mit den Variablen aus `setup.sh` (z. B. `BLOSSOM_ADMIN_EMAIL`, `BLOSSOM_PUBLIC_URL`) anlegen, dann `docker compose up -d` (Quellcode: mit `--build`). Ohne `.env` läuft der Browser-Setup.

## Was wo liegt

- Volume `blossom-data` → `/data`: `blossom.db`, `config.toml`, `secrets.toml` (0600), `models/`, `snapshots/`.
- `config.toml` und `secrets.toml` entstehen beim ersten Start aus `.env` und werden danach nicht mehr überschrieben. Weitere Optionen (Limits, Metrik, Embedding) direkt dort ändern, siehe `deploy/config.example.toml`, dann `docker compose restart`.
- Port: standardmäßig nur `127.0.0.1:8081`. Davor einen Reverse-Proxy mit HTTPS (`deploy/Caddyfile.example`) oder einen Cloudflare Tunnel (`deploy/cloudflared.example.yml`) setzen; `BLOSSOM_PUBLIC_URL` muss die öffentliche HTTPS-Adresse sein.

## Updates im Browser

Einstellungen → Update zeigt installierte und neueste Version (GitHub-Releases, nur beim Öffnen der Seite, höchstens alle 6 Stunden; abschaltbar mit `[update] check = false` in `config.toml`). Der Knopf „Jetzt aktualisieren“ braucht den Updater-Container:

```bash
# setup.sh fragt danach; von Hand in .env: BLOSSOM_UPDATER_URL=http://updater:8080, BLOSSOM_UPDATER_TOKEN=<zufällig>
# und COMPOSE_FILE=docker-compose.yml:deploy/docker/updater.compose.yml, dann
docker compose up -d
```

Der Updater (Watchtower-Fork, `nickfedor/watchtower`) läuft nur auf Knopfdruck, ersetzt ausschließlich den Blossom-Container und lässt das Volume unberührt. Er braucht den Docker-Socket, das entspricht Root auf dem Host; deshalb ist er optional. Ohne ihn zeigt die Seite den Befehl `docker compose pull && docker compose up -d`.

## Alltag

```bash
docker compose logs -f blossom
docker compose pull && docker compose up -d          # Update (Image) bzw. --build (Quellcode)
docker compose exec -u blossom blossom blossomd --config /data/config.toml token create --name agent
docker compose exec -u blossom blossom blossomd --config /data/config.toml snapshot /data/snapshots/manual.db
```

Verschlüsseltes Backup: im Browser unter Einstellungen → Backup (restic + rclone sind im Image). Manuell per Skript: `docker compose exec -u blossom blossom sh -c 'printf %s "<passwort>" > /data/restic-password; chmod 600 /data/restic-password'`, rclone-Token wie in `deploy/README.md` (Abschnitt Backup) auf einem Rechner mit Browser holen und als `/data/rclone.conf` ablegen (`[gdrive]`, `type = drive`, `scope = drive.file`, `token = ...`). Dann in `.env` ergänzen: `RESTIC_REPOSITORY=rclone:gdrive:blossom-backup`, `RESTIC_PASSWORD_FILE=/data/restic-password`, `RCLONE_CONFIG=/data/rclone.conf`, `BLOSSOM_CONFIG=/data/config.toml`, `BLOSSOM_SNAPSHOT_DIR=/data/snapshots`. Lauf: `docker compose exec -u blossom blossom blossom-backup` (Prüfung: `... blossom-backup verify`), nächtlich per Host-Cron. Passwort sichern, sonst sind die Backups unlesbar.

Alternativ das Volume sichern (`docker run --rm -v blossom_blossom-data:/d -v "$PWD":/b busybox tar czf /b/blossom-data.tgz -C /d .`) oder Snapshots wie oben.

## Code-Graphen (optional)

`docker compose build --build-arg INSTALL_GRAPHIFY=1` installiert Graphify im Image (+~300 MB); der Entrypoint schaltet `[code] enabled` dann automatisch an. Private Repos: `BLOSSOM_GITHUB_TOKEN` in `.env`.

## Image

Der Workflow „Release image“ baut auf GitHub-Runnern je Architektur nativ (amd64 und arm64) und pusht `ghcr.io/jakobneri/blossom:<tag>` und `:latest` als ein Multi-Arch-Manifest. Er startet von selbst, wenn sich die Server-Version in `Cargo.toml` auf `main` ändert (hat der Tag schon beide Architekturen, passiert nichts), legt das GitHub-Release `server-v<Version>` an (Quelle der Update-Anzeige), baut monatlich mit frischen Basis-Images neu und lässt sich manuell über „Run workflow“ starten. Der Tag ist immer `v<Server-Version>` aus `Cargo.toml` (`/health` zeigt dieselbe Version); bei abweichendem Tag bricht der Workflow ab. Die Android-App hat eigene Tags `android-v*`.

## Nur lokal (ohne Domain, ohne Google)

Das Schnellstart-Kommando oben bindet an `127.0.0.1`. Im Browser-Setup E-Mail und Passwort wählen (kein Google nötig); `BLOSSOM_PUBLIC_URL` bleibt leer. Für Zugriff aus dem LAN (Compose) `BLOSSOM_BIND=0.0.0.0` in `.env` setzen, bei `docker run` `-p 8081:8081`, aber nur in einem vertrauenswürdigen Netz, da ohne HTTPS.

## Anmeldung

Der Browser-Setup legt einen lokalen Admin (E-Mail und Passwort, argon2id) an. Zusätzlich Google-OAuth (`GOOGLE_CLIENT_ID`/`SECRET`, Redirect `<public_url>/oauth/google/callback`). Ohne Google-Daten geht der Zugriff per API-Token (siehe oben). Weitere Login-Verfahren sind separat geplant.
