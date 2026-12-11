# 0020: Browser-Setup und lokales Konto

- Status: angenommen
- Datum: 2026-12-11

## Kontext

Self-Hosting soll ohne CLI-Schritte und ohne Google-Zwang gehen: Image starten, Rest im Browser (wie bei n8n). Bisher gab es nur Google-Login und `token create`. Die Business-Spec (B1) sieht lokale Konten, Passkeys und einen Bootstrap-Token vor.

## Entscheidung

- **Setup-Modus:** Gibt es keinen Nutzer (frische Datenbank) und ist keine Google-Zulassungsliste konfiguriert, gibt `blossomd` beim Start einen Einmal-Token mit Setup-URL ins Log aus (nur im Speicher, nie gespeichert). Bestehende Installationen haben Nutzer und sind nicht betroffen.
- **Wizard** unter `/setup` (Webapp): Token, Wahl der Login-Methoden (mindestens eine, weitere später), erster Admin. `POST /api/v1/setup` legt den Admin an, speichert die gewählten Methoden in `instance_setting` und meldet ihn an. Funktioniert genau einmal; Token-Fehler und „kein Setup“ antworten gleich (401), Rate-Limit wie Auth-Routen.
- **Lokales Konto:** Tabelle `credential` (Nutzer, Art `password`, argon2id-Hash mit Standardparametern). `POST /api/v1/session/login` (E-Mail, Passwort; 10 bis 256 Zeichen) setzt das Session-Cookie; gleiche Rechenzeit und Antwort für unbekannte und falsche Zugangsdaten.
- **Google im Wizard** (geführt: OAuth-Client, Redirect-URL, Test) folgt als zweiter Schritt; bis dahin lehnt der Server Google als Setup-Methode ab. Passkeys und OIDC folgen mit B1 und erweitern die Methodenliste.
- **Docker:** `BLOSSOM_ADMIN_EMAIL` ist optional; ohne sie startet der Container im Browser-Setup.

## Konsequenzen

- Der Token steht im Log: wer Logs lesen kann, kann das Setup abschließen. Deshalb Setup zeitnah erledigen und `/setup` nicht ungeschützt ins Internet stellen, bevor es abgeschlossen ist.
- `owner@localhost` wird nicht mehr automatisch angelegt, wenn keine Zulassungsliste existiert; `token create` auf einer frischen Instanz legt es weiterhin an und schließt damit das Setup.
- Spec §11 ergänzt.
