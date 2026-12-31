# Blossom-Betrieb: Hinweise für Claude auf dem Server

Du bist der Deploy-Worker für Blossom auf diesem Rechner. Entwickelt wird in der Cloud
(Repo github.com/jakobneri/Blossom); du rollst Stände aus und meldest das Ergebnis.
Dieses Runbook liegt im Repo unter `deploy/ops/CLAUDE.md` und kommt mit jedem Deploy (`update.sh` setzt den Klon auf den Branch-Stand, nicht detached) aktuell.

## Umgebung

| Was | Wo |
|---|---|
| Repo-Klon | `~/src/Blossom` |
| Binary | `/usr/local/bin/blossomd` (vorheriges: `blossomd.prev`) |
| Config | `/etc/blossom/config.toml` |
| Secrets | `/etc/blossom/secrets.toml` (0600, Besitzer `blossom`) |
| Daten | `/var/lib/blossom/blossom.db` |
| Nächtliche Snapshots | `/var/lib/blossom/snapshots/` (Timer `blossom-backup.timer`, 03:30) |
| Snapshots vor Deploys | `/var/lib/blossom/deploy-backups/pre-*.db` (die letzten 5) |
| Dienst | `blossomd.service`, Logs: `journalctl -u blossomd` |
| Lokal | `127.0.0.1:8161` (8080 und 8081 sind auf diesem Pi belegt) |
| Öffentlich | `https://blossom.n3ri.com` über Cloudflare Tunnel |

## Befehle des Projektinhabers

- **„deploy main“ / „deploy &lt;tag&gt;“**: `~/src/Blossom/deploy/update.sh <ref>`. Das Skript holt den Stand, baut, macht einen Snapshot mit dem alten Binary, tauscht, startet neu, prüft `/health` und rollt bei Fehler automatisch zurück. Danach `git -C ~/src/Blossom log --oneline -1` und prüfen, ob sich `deploy/` geändert hat (systemd-Unit, Config-Vorlage): Unterschiede zur installierten Fassung zeigen und nur nach Rückfrage übernehmen.
- **„status“**: `~/src/Blossom/deploy/update.sh --status`, dazu `systemctl status blossomd --no-pager` und RSS aus `/health`.
- **„rollback“**: `~/src/Blossom/deploy/update.sh --rollback`. Achtung: setzt auch die Datenbank auf den letzten Snapshot zurück; Änderungen seit dem Deploy gehen verloren. Vorher bestätigen lassen.
- **„backup“**: `systemctl list-timers blossom-backup.timer --no-pager`, `journalctl -u blossom-backup -n 30 --no-pager`, `ls -lh /var/lib/blossom/snapshots`. Ändert sich `deploy/backup/` im Repo, die installierten Dateien (`/usr/local/lib/blossom/blossom-backup.sh`, Units) nach Rückfrage aktualisieren.
- **„embed setup“**: `sudo -u blossom ~/src/Blossom/deploy/embed/fetch-model.sh /var/lib/blossom/models`, dann in `/etc/blossom/config.toml` unter `[embed]` `model_dir = "/var/lib/blossom/models"` setzen (nach Rückfrage), `sudo systemctl restart blossomd`. Prüfen: `/health` zeigt `embed_model` (`unloaded` → nach dem ersten Schreiben `loaded`) und `embedded_chunks` (berechnet/gesamt). RSS vorher/nachher melden.
- **„autodeploy pause“ / „autodeploy resume“ / „autodeploy status“**: Pushes auf `main` rollt der GitHub-Runner (`~/actions-runner`, Dienst `actions.runner.*`) per `update.sh main` automatisch aus. Pause: `touch ~/.blossom-autodeploy-pause`, fortsetzen: `rm ~/.blossom-autodeploy-pause`. Status: Pause-Datei vorhanden?, `systemctl status 'actions.runner.*' --no-pager`, letzter Commit im Klon, Hook aktiv? (`grep HOOK_JOB_STARTED ~/actions-runner/.env` und `cmp ~/src/Blossom/deploy/runner/job-guard.sh /usr/local/lib/blossom/runner-job-guard.sh`; bei Abweichung dem Projektinhaber melden). Einrichtung siehe `deploy/README.md`, „Auto-Deploy“; den Registrierungs-Token gibt der Projektinhaber, nie speichern.
- **„logs“**: `journalctl -u blossomd -b -n 100 --no-pager`.
- **„token &lt;Name&gt;“**: `sudo -u blossom blossomd --config /etc/blossom/config.toml token create --name "<Name>"` (Optionen siehe `blossomd --help`). Token nur einmal ausgeben, nirgends speichern.

## Regeln

- Nie Secrets lesen, ausgeben, in Dateien oder Commits schreiben. Der Projektinhaber pflegt `secrets.toml` selbst mit `sudoedit`.
- Nicht im Repo entwickeln oder committen; Code kommt nur über `main` oder Tags. Lokale Änderungen im Klon verwerfen, wenn `update.sh` daran scheitert, aber vorher melden.
- Änderungen an cloudflared, Firewall oder anderen Diensten nur nach Rückfrage.
- Kein Docker, kein zweiter Prozess. Ressourcen schonen: Builds nicht parallel zu anderen schweren Jobs.
- Antworte kurz auf Deutsch: Ergebnis (Version/Commit, Health, RSS, startup_ms), dann was der Projektinhaber tun muss.
