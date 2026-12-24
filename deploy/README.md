# Deployment (self-hosted)

Spec §16. Docker-Variante: `deploy/docker/README.md`. Hier: ein Binary, systemd, davor Cloudflare Tunnel oder ein eigener Reverse-Proxy mit TLS. Läuft auf jedem Linux mit systemd (x86_64 oder aarch64); Referenz ist ein Raspberry Pi 5.

| Datei | Ziel auf dem Server |
|---|---|
| `blossomd.service` | `/etc/systemd/system/blossomd.service` |
| `config.example.toml` | `/etc/blossom/config.toml` |
| `secrets.example.toml` | `/etc/blossom/secrets.toml` (Rechte `0600`, Besitzer `blossom`) |
| `cloudflared.example.yml` | Ingress-Eintrag im Cloudflare Tunnel |
| `Caddyfile.example` | Alternative: Reverse-Proxy mit automatischem TLS |
| `update.sh` | Update mit Snapshot und Rollback (aus dem Repo-Klon ausführen) |
| `../.github/workflows/deploy.yml` | Auto-Deploy über einen self-hosted Runner (siehe unten) |
| `runner/job-guard.sh` | Pre-Job-Hook für den Deploy-Runner: lässt nur `deploy.yml` von `main` laufen |
| `ops/CLAUDE.md` | Runbook für Claude Code als Deploy-Worker auf dem Server |
| `backup/blossom-backup.sh` | nächtlicher Snapshot + optional restic → `/usr/local/lib/blossom/` |
| `backup/blossom-backup.{service,timer}` | systemd-Timer dafür (03:30) |
| `backup/backup.env.example` | `/etc/blossom/backup.env` (0600): restic-Repository |
| `backup/setup-gdrive.sh` | einmalige Einrichtung: verschlüsseltes Backup nach Google Drive |
| `code/push-graph.sh` | Auf dem Entwicklerrechner: Graphify-Graph erzeugen und hochladen |

Voraussetzungen: Linux mit systemd und glibc ≥ 2.30 (z. B. Debian 11+, Ubuntu 20.04+, Raspberry Pi OS Bookworm). Das Binary kommt aus dem Release-Workflow (Artefakt `blossomd-<target>`) oder lokal per `cargo zigbuild --release --target aarch64-unknown-linux-gnu -p blossomd`. Die Webapp wird dabei eingebettet, wenn vorher `cd web && npm ci && npm run build` lief (Node.js 22+ nur zum Bauen); ohne sie laufen API, MCP und Login trotzdem.

Ersteinrichtung:

```bash
sudo useradd --system --home /var/lib/blossom --shell /usr/sbin/nologin blossom
sudo install -d -o blossom -g blossom -m 0750 /var/lib/blossom
sudo install -d -m 0755 /etc/blossom
sudo install -m 0755 blossomd /usr/local/bin/blossomd
sudo install -m 0644 deploy/config.example.toml /etc/blossom/config.toml
sudo install -o blossom -g blossom -m 0600 deploy/secrets.example.toml /etc/blossom/secrets.toml
sudo install -m 0644 deploy/blossomd.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now blossomd
```

Update: `deploy/update.sh [main|<tag>]` baut aus dem Repo-Klon, sichert die Datenbank mit `blossomd snapshot` (`VACUUM INTO`) und prüft den Snapshot (Integritätsprüfung mit dem frisch gebauten `blossomd verify` (gleiche SQLite wie der Server), ohne `verify` im Binary (nie das sqlite3 des Hosts) Dateikopf und Größe; fehlt, leer oder defekt: Abbruch vor dem Tausch; ohne Datenbank bei installiertem Binary ebenfalls, außer `BLOSSOM_ALLOW_NO_DB=1`; eine Erstinstallation ohne Binary braucht keinen; nur der Snapshot: `update.sh --snapshot-only`), tauscht das Binary, startet neu und rollt bei fehlgeschlagenem Health-Check automatisch zurück (`--rollback` manuell, `--status` zum Prüfen). Migrationen laufen beim Start. Für einen Claude-Code-Deploy-Worker auf dem Server: `deploy/ops/CLAUDE.md`.

## Update im Browser (systemd, optional)

Einstellungen → Update und das Auto-Update (Einstellungen → Zeitpläne) können auch einen nativen Server aktualisieren. `blossomd` läuft ohne Rechte und schreibt dafür nur eine Anforderungsdatei (`server-v<Version>`); eine Path-Unit startet daraufhin `update.sh <Tag>` (mit Snapshot, Health-Check und Rollback). Das Release `server-v<Version>` legt `release-image.yml` an.

Einrichten (einmal; `$USER` = Benutzer mit Repo-Klon und `sudo` für `update.sh`, `$REPO` = Klon):

```bash
REPO=~/src/Blossom
sudo install -d -m 0755 /usr/local/lib/blossom
sudo install -o root -g root -m 0755 $REPO/deploy/update-request.sh /usr/local/lib/blossom/update-request.sh
sed -e "s|@DEPLOY_USER@|$USER|" -e "s|@REPO@|$REPO|" $REPO/deploy/blossom-update.service | sudo tee /etc/systemd/system/blossom-update.service >/dev/null
sudo install -m 0644 $REPO/deploy/blossom-update.path /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now blossom-update.path
# In /etc/blossom/config.toml:  [update]  trigger_file = "/var/lib/blossom/update-request"
sudo systemctl restart blossomd
```

Prüfen: Einstellungen → Update zeigt dann „Jetzt aktualisieren“. Ohne `trigger_file` (und ohne Updater-Container bei Docker) zeigt die Seite nur den Befehl. Das Skript liegt root-eigen unter `/usr/local/lib/blossom/`, nach Änderungen daran den `install`-Befehl wiederholen. Neben Auto-Deploy von `main` ist das der Weg für Releases; beide nutzen dieselbe Sperre in `update.sh`.

## Auto-Deploy (optional)

`.github/workflows/deploy.yml` rollt jeden Push auf `main`, der Code ändert (`crates/`, `web/`, `Cargo.*`, `update.sh`), mit `update.sh main` aus. Der Job läuft auf einem self-hosted Runner mit Label `blossom-deploy` auf dem Server selbst; das kostet keine Actions-Minuten und braucht keine eingehende Verbindung. Ohne Runner bleibt der Job wartend und es passiert nichts. Manuell anstoßen: Actions → Deploy → „Run workflow“.

Einrichten (einmal, als der Benutzer, dem der Repo-Klon gehört und der `sudo` ohne Passwort für `update.sh` hat):

1. GitHub → Repo → Settings → Actions → Runners → „New self-hosted runner“, Linux, passende Architektur (Pi: ARM64). Die dort gezeigten Befehle für Download und `./config.sh` ausführen, z. B. in `~/actions-runner`. Bei `config.sh` als zusätzliches Label `blossom-deploy` angeben (oder `--labels blossom-deploy`).
2. Als Dienst installieren: `cd ~/actions-runner && sudo ./svc.sh install "$USER" && sudo ./svc.sh start`.
3. Abweichende Pfade in `~/actions-runner/.env` setzen (`BLOSSOM_REPO=…`, `PATH=…` mit Node.js), dann `sudo ./svc.sh stop && sudo ./svc.sh start`. `~/.cargo/bin` ergänzt der Workflow selbst.
4. Runner absichern (Pflicht, sobald außer dir jemand Schreibrechte hat), siehe unten.

### Runner absichern

Wer Schreibrechte hat, kann in einem eigenen Branch einen Workflow mit `runs-on: self-hosted` pushen. Der liefe auf dem Server mit den Rechten des Runner-Benutzers, ganz ohne Merge. Die Bedingungen in `deploy.yml` helfen dagegen nicht, weil ein fremder Workflow seine eigene Datei mitbringt. Runner-Gruppen mit Workflow-Beschränkung gibt es nur in Organisationen, deshalb prüft ein Pre-Job-Hook auf dem Server jeden Job, bevor ein Schritt läuft:

```bash
sudo install -d -m 0755 /usr/local/lib/blossom
sudo install -o root -g root -m 0755 ~/src/Blossom/deploy/runner/job-guard.sh /usr/local/lib/blossom/runner-job-guard.sh
echo 'ACTIONS_RUNNER_HOOK_JOB_STARTED=/usr/local/lib/blossom/runner-job-guard.sh' >> ~/actions-runner/.env
cd ~/actions-runner && sudo ./svc.sh stop && sudo ./svc.sh start
```

Der Hook lässt nur Jobs zu (Ereignis `push`, `workflow_dispatch` oder `schedule`; `pull_request` und `pull_request_target` nie, auch nicht von Forks, wichtig seit das Repo öffentlich ist), deren Workflow `.github/workflows/deploy.yml` `release-image.yml` (Docker-Image nach ghcr) oder `release-apk.yml` (APK als GitHub Release veröffentlichen, APK vorher nach `~/release-assets/` kopieren) von `refs/heads/main` ist, ausgelöst per `push` oder `workflow_dispatch` von einem erlaubten Konto (Standard: Besitzer des Repos; weitere per `BLOSSOM_RUNNER_ALLOWED_ACTORS=a,b` in `.env`). Alles andere scheitert in „Set up runner“ mit `runner guard: job rejected`, bevor Code aus dem Workflow läuft. Der Hook liegt root-eigen außerhalb von Klon und Runner-Verzeichnis, damit ein Job ihn nicht verändern kann; nach Änderungen an `deploy/runner/` den `install`-Befehl wiederholen.

Grenzen: Was auf `main` landet, läuft beim Deploy weiterhin mit den Rechten des Runner-Benutzers (`update.sh`, `build.rs`, npm-Skripte). Fremde PRs deshalb vor dem Merge auf Änderungen an `deploy/`, `.github/`, `build.rs`, `Cargo.*` und `web/package*.json` prüfen. `main` selbst schützt ein Ruleset (nur Admins dürfen mergen).

Pausieren, z. B. während ein anderer Agent über Nacht viel auf `main` mergt:

- auf dem Server: `touch ~/.blossom-autodeploy-pause` (fortsetzen: `rm ~/.blossom-autodeploy-pause`); Läufe werden dann als übersprungen beendet,
- oder ohne Server-Zugriff: Repo-Variable `AUTODEPLOY=off` (Settings → Secrets and variables → Actions → Variables).

Mehrere Merges kurz hintereinander ergeben einen Deploy: Der Job `quiet` wartet erst auf Ruhe (Standard 2 Minuten, Repo-Variable `AUTODEPLOY_QUIET_MINUTES`, `0` = sofort), und jeder neue Push startet die Wartezeit neu; danach baut `deploy` einmal den dann aktuellen `main`. Ein einzelner Merge geht dadurch entsprechend später live. Die Wartezeit belegt den Runner (läuft dort ohne Actions-Minuten), andere Runner-Jobs wie das Image-Release warten so lange.

`update.sh` hält während Deploy und Rollback eine Sperre (`/tmp/blossom-update.lock`), damit ein manueller Lauf und der Auto-Deploy nicht gleichzeitig bauen. Schlägt der Health-Check fehl, rollt `update.sh` wie gewohnt zurück und der Job wird rot. Der Runner ist nur an dieses Repo gebunden; PR-Workflows laufen weiter auf `ubuntu-latest`, und alles außer `deploy.yml` von `main` weist der Hook ab.

## Prüfen

```bash
systemctl status blossomd                      # läuft, Speicher in der Zeile „Memory“
journalctl -u blossomd -b | grep ready          # startup_ms: Zeit bis bereit
curl -s http://127.0.0.1:8081/health           # status, rss_bytes, database.schema_version
```

Budget (Spec §6): RAM idle < 50 MB, Start < 1 s, CPU idle ≈ 0 %. Referenzwerte auf x86_64 (M0): RSS 6,6 MB, Start inkl. Migration 3 ms.

## Backup

```bash
sudo install -d -m 0755 /usr/local/lib/blossom
sudo install -m 0755 deploy/backup/blossom-backup.sh /usr/local/lib/blossom/
sudo install -m 0644 deploy/backup/blossom-backup.service deploy/backup/blossom-backup.timer /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now blossom-backup.timer
sudo systemctl start blossom-backup.service && journalctl -u blossom-backup -n 20   # Probelauf
```

Ohne weitere Einrichtung bleiben die letzten 7 Snapshots in `/var/lib/blossom/snapshots`. Aufbewahrung im restic-Repo: 7 täglich, 4 wöchentlich, 12 monatlich.

### Verschlüsselt nach Google Drive im Browser

Einstellungen → Backup: „Mit Google Drive verbinden“ (Zustimmung mit `drive.file`, nur selbst angelegte Dateien), dann ein Passwort setzen (mind. 12 Zeichen, nicht änderbar, in den Passwortmanager legen). Danach sichert Blossom alle 24 Stunden von selbst; „Jetzt sichern“ startet sofort. Zugang, Passwort und Status liegen in `<data_dir>/backup/` (0600, im Datenverzeichnis, weil `/etc/blossom` unter systemd schreibgeschützt ist). Der Google-Client ist derselbe wie beim Login; die Weiterleitungs-URI bleibt `/oauth/google/callback`, in der Google Console ist nichts zu ändern. `restic` und `rclone` müssen auf dem Server liegen (`deploy/update.sh` installiert sie per apt, das Docker-Image bringt sie mit). Steht die Google-App im Teststatus, läuft der Drive-Zugang nach 7 Tagen ab: Zustimmungsbildschirm auf „In Produktion“ stellen. Den systemd-Timer unten dann nicht zusätzlich aktivieren.

### Alternative per Skript (ohne Weboberfläche)

restic verschlüsselt clientseitig (AES-256, Passwort nur bei dir); Google sieht nur Chiffretext. Einmalig:

1. Auf dem Pi `sudo deploy/backup/setup-gdrive.sh` starten (installiert `restic`/`rclone`, fragt das Passwort ab, legt Dateien mit 0600 an).
2. Wenn es nach dem Token fragt: auf deinem Rechner mit Browser `rclone authorize "drive" "" "" --drive-scope drive.file` ausführen, im Google-Konto zustimmen, den ausgegebenen JSON-Token einfügen. Scope `drive.file`: rclone sieht nur selbst angelegte Dateien, nicht dein restliches Drive.
3. Das Skript macht einen Probelauf (legt `blossom-backup` in Drive an). Danach läuft es nachts per Timer; sonntags folgt automatisch eine Prüfung samt Test-Wiederherstellung.

**Das restic-Passwort in den Passwortmanager legen: ohne es sind die Backups unlesbar.** Es steht nur in `/etc/blossom/restic-password`, nie im Repo.

Prüfen: `sudo -u blossom bash -c 'set -a; . /etc/blossom/backup.env; /usr/local/lib/blossom/blossom-backup.sh verify'`.
Wiederherstellen (auf neuem Rechner mit Passwort und rclone-Config): `restic dump --tag blossom latest blossom.db > blossom.db`, bei gestopptem `blossomd` nach `/var/lib/blossom/blossom.db` kopieren (Besitzer `blossom`). Dazu den Schlüssel für verknüpfte Instanzen: `restic dump --tag blossom-key latest remote.key > /var/lib/blossom/remote.key` (Rechte 0600, Besitzer `blossom`). Fehlt er, startet Blossom trotzdem; die Verbindungen zu fremden Instanzen müssen dann neu eingetragen werden.

Synology statt Drive: `backup.env.example` (SFTP-Variante), `restic init` übernimmt das Skript beim ersten Lauf.

## Google-Login

Im Google-Cloud-Projekt einen OAuth-Client vom Typ „Webanwendung“ anlegen, Weiterleitungs-URI `https://<domain>/oauth/google/callback`. Client-ID und Secret in `/etc/blossom/secrets.toml` eintragen (`sudoedit`), `server.public_url` und `auth.allowed_google_accounts` in der Config setzen, dann `sudo systemctl restart blossomd`. Im Log steht `google login enabled`. Anmelden über `https://<domain>/oauth/google/login`; danach zeigt `/api/v1/session` die Session.

## API-Token

Bis Google-Login und OAuth fertig sind (M1), greifen Clients mit einem API-Token zu:

```bash
sudo -u blossom blossomd --config /etc/blossom/config.toml token create --name "Claude Code" --kind agent
# optional: --scopes notes:read,notes:write,knowledge:read,knowledge:write,admin
curl -s -H "Authorization: Bearer <token>" http://127.0.0.1:8081/api/v1/notes
```

Das Token wird nur einmal angezeigt. Widerrufen: `DELETE /api/v1/clients/{id}` (Scope `admin`). Die API-Beschreibung liegt unter `/api/v1/openapi.json`.

## Erreichbarkeit

**Cloudflare Tunnel:** In der bestehenden cloudflared-Config einen Ingress-Eintrag wie in `cloudflared.example.yml` ergänzen (vor dem `http_status:404`-Fallback), dann den DNS-Eintrag anlegen und cloudflared neu starten:

```bash
cloudflared tunnel route dns <tunnel-name> blossom.example.com
sudo systemctl restart cloudflared
curl -s https://blossom.example.com/health
```

In `config.toml` `server.public_url` auf die öffentliche URL setzen und `server.client_ip_header = "CF-Connecting-IP"`, damit die Rate-Limits pro echter Client-IP greifen (bei Caddy `X-Forwarded-For`). Den Header nur setzen, wenn `listen` auf `127.0.0.1` steht, sonst ist er fälschbar. Kein Cloudflare Access vor `/mcp`, `/oauth`, `/.well-known`.

**Alternativ Caddy:** `Caddyfile.example` übernehmen; Caddy holt das TLS-Zertifikat selbst.

**Kompression:** `blossomd` komprimiert selbst nicht (spart Abhängigkeiten und CPU). Cloudflare komprimiert JSON automatisch, bei Caddy sorgt `encode zstd gzip` dafür. Das betrifft vor allem `/api/v1/graph`.

## Embeddings (semantische Suche)

Ohne Modell läuft Blossom mit Volltextsuche. Für die hybride Suche und `similar`-Kanten einmalig Modell und ONNX Runtime holen (ADR 0004):

```bash
sudo -u blossom deploy/embed/fetch-model.sh /var/lib/blossom/models
```

Dann in `config.toml` unter `[embed]` `model_dir = "/var/lib/blossom/models"` setzen und `blossomd` neu starten. Das Modell wird beim ersten Bedarf geladen und nach `unload_after_idle_secs` Leerlauf entladen (geladen ≈ 440 MB RSS auf dem Pi 5). Mit genug RAM `unload_after_idle_secs = 0` (nie entladen) und `preload = true` (beim Start laden) setzen: dann gibt es keine Ladezeit von ≈ 1 s bei der ersten Suche; vorhandene Inhalte rechnet ein Hintergrund-Worker nach. Fortschritt: `curl -s http://127.0.0.1:8081/health` → `embedded_chunks` (berechnet, gesamt).

## Agenten verbinden (MCP)

Endpoint `https://<domain>/mcp` (Streamable HTTP, zustandslos). Anmeldung über den eingebauten OAuth-Server: der Client bekommt beim ersten Aufruf 401 mit Verweis auf `/.well-known/oauth-protected-resource/mcp`, registriert sich selbst und öffnet die Anmeldeseite (Google-Login, dann Freigabe der Scopes). Voraussetzung: `server.public_url` ist gesetzt.

- **Claude (claude.ai, Desktop, Mobile):** Einstellungen → Connectors → Custom Connector hinzufügen, URL `https://<domain>/mcp`.
- **Claude Code:** `claude mcp add --transport http blossom https://<domain>/mcp`, dann in Claude Code `/mcp` → blossom → Authenticate.
- **Gemini CLI:** in `~/.gemini/settings.json`:

  ```json
  { "mcpServers": { "blossom": { "httpUrl": "https://<domain>/mcp" } } }
  ```

  Danach `/mcp auth blossom`.
- **Ohne OAuth** (Skripte, Tests): API-Token wie oben erzeugen und als Header mitgeben, z. B. `claude mcp add --transport http blossom https://<domain>/mcp --header "Authorization: Bearer bls_…"`.

Tools: `search`, `get_note`, `create_note`, `update_note`, `move_note`, `delete_note`, `list_folder`, `add_knowledge`, `update_knowledge`, `forget_knowledge`, `get_entity`, `link`. Resources: `blossom://note/{id}`, `blossom://knowledge/{id}`, `blossom://entity/{id}`.

## Code-Graphen (Graphify)

Code-Repositories werden lokal mit Graphify (nur AST, ohne LLM) geparst und als `graph.json` hochgeladen (ADR 0010); auf dem Server ist kein Python oder `tree-sitter` nötig:

```bash
export BLOSSOM_TOKEN="bls_..."
export BLOSSOM_URL="https://<domain>"
deploy/code/push-graph.sh /pfad/zum/repo --name blossom --project Blossom
```

Ist `graphify` installiert, führt das Skript `GRAPHIFY_BACKEND=none graphify .` im Repo aus; ansonsten lädt es eine vorhandene `graphify-out/graph.json` nach `POST /api/v1/code-graphs` hoch (Scope `notes:write`, Limit 16 MB).

### Server baut Code-Graphen selbst (ADR 0019)

`blossomd` klont ein GitHub-Repo flach (`git`), lässt Graphify darüber laufen und importiert das Ergebnis, ohne Upload und ohne Token-Handarbeit:

- MCP-Tool `import_code_repo` (`repo: "owner/repo"`), REST `POST /api/v1/code-graphs/import-repo` mit `{"repo": "owner/repo", "name": "…", "project": "…"}`. Ein erneuter Aufruf aktualisiert den Graphen.
- Voraussetzung auf dem Server: `git` und Graphify. `deploy/update.sh` ruft `deploy/code/install-graphify.sh` auf (venv in `/opt/blossom/graphify`); schlägt das mangels `sudo` fehl, einmal von Hand: `sudo deploy/code/install-graphify.sh`.
- Private Repos: ein fine-grained GitHub-Token (nur „Contents: read“ auf die Repos) als `github_token` in `/etc/blossom/secrets.toml`, danach `sudo systemctl restart blossomd`. Das Token geht nur per Umgebung an `git`, nie in Argumente, Logs oder die DB.
- `[code]` in der Config: `enabled`, `git_bin`, `graphify_bin`, `timeout_secs`. Es läuft höchstens ein Import gleichzeitig; Klon und Graphify teilen sich das `MemoryMax` des Dienstes.

### Öffentliches Repo: Einstellungen

Auf GitHub (nicht per API setzbar): Settings → Actions → General → „Fork pull request workflows from outside collaborators“ auf **Require approval for all outside collaborators**, „Send write tokens to workflows from fork pull requests“ aus, Workflow-Berechtigung des `GITHUB_TOKEN` auf „Read repository contents“ (die Release-Workflows fordern `contents: write` bzw. `packages: write` selbst an). Der Pre-Job-Hook oben bleibt die eigentliche Absicherung des Runners. GitHub-gehostete Runner (`rust.yml`, `web.yml`) kosten in öffentlichen Repos keine Minuten.
