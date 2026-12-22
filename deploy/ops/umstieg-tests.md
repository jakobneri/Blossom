# Umstiegs-Tests: Rollback-Probe und Docker-Release-Test

Zwei Skripte, die vor einem Server-Release laufen. Sie benutzen nur erfundene Daten und nie die echte Datenbank.

## Rollback-Probe (`rollback-probe.sh`)

```bash
cargo build --release -p blossomd              # neue Version
git worktree add /tmp/alt <alter-Tag-oder-Commit> && (cd /tmp/alt && mkdir -p web/dist && cargo build --release -p blossomd)
deploy/ops/rollback-probe.sh --old /tmp/alt/target/release/blossomd --new target/release/blossomd
# optional mit Kopie der echten Datenbank (nur ein Snapshot, `blossomd snapshot <Datei>`):
#   --db /pfad/snapshot.db
```

Der neue Server migriert die Kopie, legt Einträge an, ändert und verschiebt sie. Danach startet der alte Server auf derselben Datenbank, und Lesen, Suchen, Schreiben, Verschieben, Löschen und die Datenbank-Integrität werden geprüft.

**Beschlossen:** Der Server verweigert den Start auf einer Datenbank mit neuerem Schema („database schema version N is newer than this blossomd supports"). Rollback geht deshalb über den Snapshot vor dem Deploy (`update.sh --rollback`), Änderungen seit dem Deploy gehen verloren. Die Probe erwartet diese Verweigerung und prüft dann, dass der alte Server mit dem Snapshot vor der Migration startet, die alten Einträge liest, sucht und schreibt. Mit `--strict` zählt die Verweigerung als Fehler (alter Server muss auf der migrierten Datenbank laufen).

## Docker-Release-Test (`docker-release-test.sh`)

```bash
deploy/ops/docker-release-test.sh --new ghcr.io/jakobneri/blossom:v<neu> --old ghcr.io/jakobneri/blossom:v<alt> --asset heros --asset atkinson
```

A) Frischer Start auf leerem Volume (Einrichtung im Browser): Health, Setup-Token, `/setup`, Weboberfläche samt aller verlinkten Dateien und Schriften, `--asset`-Muster, kein Root. B) Update vom alten Image auf derselben Datenbank: Migration, Lesen, Suchen, Schreiben, Snapshot-Befehl, Neustart. Ohne `--old` läuft nur A. Zum lokalen Bauen vorher `docker build -t blossom:test .` und dieses Tag angeben.

Die ghcr-Images sind arm64 (Pi). Auf einem x86_64-Host braucht es `qemu-user-static` und eine binfmt-Registrierung mit Flag `F`. Das Go-Programm `gosu` hängt unter qemu-user; für den Test dann ein abgeleitetes Image mit `gosu` als Skript (`exec setpriv --reuid=blossom --regid=blossom --init-groups "$@"`) verwenden. Auf dem Pi oder einem arm64-Host ist das nicht nötig.
