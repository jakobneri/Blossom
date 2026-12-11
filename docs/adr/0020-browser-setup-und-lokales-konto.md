# 0020: Browser-Setup und lokales Konto

- Status: angenommen
- Datum: 2026-12-11

## Kontext

Self-Hosting soll ohne CLI-Schritte und ohne Google-Zwang gehen: Image starten, Rest im Browser (wie bei n8n). Bisher gab es nur Google-Login und `token create`. Die Business-Spec (B1) sieht lokale Konten, Passkeys und einen Bootstrap-Token vor.

## Entscheidung

- **Setup-Modus:** Gibt es keinen Nutzer (frische Datenbank) und ist keine Google-Zulassungsliste konfiguriert, gibt `blossomd` beim Start einen Einmal-Token mit Setup-URL ins Log aus (nur im Speicher, nie gespeichert). Bestehende Installationen haben Nutzer und sind nicht betroffen.
- **Wizard** unter `/setup` (Webapp): Token, Wahl der Login-Methoden (mindestens eine, weitere später), erster Admin. `POST /api/v1/setup` legt den Admin an, speichert die gewählten Methoden in `instance_setting` und meldet ihn an. Funktioniert genau einmal; Token-Fehler und „kein Setup“ antworten gleich (401), Rate-Limit wie Auth-Routen.
- **Lokales Konto:** Tabelle `credential` (Nutzer, Art `password`, argon2id-Hash mit Standardparametern). `POST /api/v1/session/login` (E-Mail, Passwort; 10 bis 256 Zeichen) setzt das Session-Cookie; gleiche Rechenzeit und Antwort für unbekannte und falsche Zugangsdaten.
- **Google im Wizard:** geführte Einrichtung (Anleitung für die Google Cloud Console, Redirect-URL, Client-ID und Secret). `POST /api/v1/setup/google` (Setup-Token oder Admin-Session) schreibt `server.public_url` und die Zulassungsliste in `config.toml` und das Secret in die Secrets-Datei (0600, bestehende Einträge und Kommentare bleiben) und startet den Prozess per `exec` neu. Der Neustart ist nötig, weil Google-Login, OAuth-Server und MCP-Hosts beim Start aus der Konfiguration entstehen. Danach testet der Admin die Anmeldung mit Google. Mit Google als einziger Methode entsteht der Admin über die Zulassungsliste; bei Fehlkonfiguration hilft `blossomd token create --kind web`. Sind beide Methoden gewählt, gilt für Google die E-Mail des lokalen Admins. Passkeys und OIDC folgen mit B1 und erweitern die Methodenliste.
- **Docker:** `BLOSSOM_ADMIN_EMAIL` ist optional; ohne sie startet der Container im Browser-Setup.

## Konsequenzen

- Ist die Konfiguration nicht beschreibbar (z. B. `/etc/blossom` unter systemd mit `ProtectSystem=strict`), meldet der Wizard das und nennt den manuellen Weg.
- Der Token steht im Log: wer Logs lesen kann, kann das Setup abschließen. Deshalb Setup zeitnah erledigen und `/setup` nicht ungeschützt ins Internet stellen, bevor es abgeschlossen ist.
- `owner@localhost` wird nicht mehr automatisch angelegt, wenn keine Zulassungsliste existiert; `token create` auf einer frischen Instanz legt es weiterhin an und schließt damit das Setup.
- Spec §11 ergänzt.
