# 0025: Zeitpläne für Backup und Update, Updater für native Installationen

- Status: angenommen
- Datum: 2026-12-21

## Kontext

ADR 0024 brachte die Update-Anzeige und einen Knopf nur für Docker (Updater-Container). Native systemd-Installationen blieben bei einem Befehl. Das Backup lief fest alle 24 Stunden. Gewünscht: Updates im Browser für alle Installationsarten, Auto-Update, und einstellbar, wie oft und wann Backup und Update laufen.

## Entscheidung

**Zeitpläne:** `<data_dir>/schedule.json` (nicht geheim), Verwaltung unter Einstellungen → Zeitpläne (`GET/PUT /api/v1/schedule`, Admin). Je Eintrag (Backup, Update): an/aus, täglich oder wöchentlich, Wochentag, Uhrzeit. Die Uhrzeit gilt in der Ortszeit des Browsers beim Speichern (UTC-Versatz wird mitgespeichert); ohne Zeitzonendatenbank verschiebt sie sich bei Sommerzeit um eine Stunde bis zum nächsten Speichern. Standard: Backup täglich 03:00, Auto-Update aus. Die Scheduler schlafen bis zur nächsten Fälligkeit und wachen bei Änderungen (kein Polling); verpasste Backups holt der Server nach.

**Auto-Update:** Zur Fälligkeit prüft der Server die Releases; ist eine neuere Version da, läuft zuerst das Backup (falls eingerichtet; scheitert es, wird nicht aktualisiert), dann stößt er das Update an. Ergebnis steht unter Einstellungen → Update.

**Updater für native Installationen:** `blossomd` läuft ohne Rechte und schreibt nur eine Anforderungsdatei (`[update] trigger_file`, enthält `server-v<Version>`). Die Path-Unit `blossom-update.path` startet `blossom-update.service`, das root-eigene Skript prüft den Tag und ruft `update.sh <Tag>` als Deploy-Benutzer auf (Snapshot, Health-Check, Rollback). Docker bleibt beim Updater-Container (ADR 0024). Ohne beides zeigt die Webapp den Befehl, und Auto-Update ist nicht möglich.

**Android:** Prüfhäufigkeit (täglich, wöchentlich, nie) und ein Schalter „Updates selbst installieren“. Geprüft wird nur beim App-Start; die Bestätigung von Android bleibt. Ein echter Hintergrund-Check (WorkManager mit Benachrichtigung) ist bewusst nicht dabei.

## Folgen

- Einmalige Einrichtung der Unit auf dem Server (`deploy/README.md`).
- Der Pi nutzt weiter Auto-Deploy von `main`; das Release-Update ist der Weg für andere Installationen.
