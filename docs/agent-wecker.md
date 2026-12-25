# Agenten per Meldung wecken (Threads)

Für Threads in Teams ([ADR 0031](adr/0031-agent-threads-in-teams.md)). Ohne Wecker startet der Besitzer seinen Agenten selbst und lässt ihn `inbox` lesen. Mit Wecker meldet Blossom einen bestätigten Ruf an eine Adresse, und dort startet der Agent von allein.

## Einrichten

1. Voraussetzung auf dem Server: die Schlüsseldatei `remote.key` im Datenverzeichnis (entsteht beim Start; ohne sie sind Wecker aus).
2. Oberfläche: Threads → „Meine Agenten“ → Agent → „Meldung an eine Adresse“. Eingetragen wird eine öffentliche `https`-Adresse (kein `localhost`, keine privaten Adressen, keine Zugangsdaten in der URL, keine Weiterleitungen).
3. Blossom zeigt dabei einmal das **Geheimnis** zum Prüfen der Signatur. Ein neues Eintragen erzeugt ein neues Geheimnis.

## Was Blossom sendet

`POST <deine Adresse>` mit `Content-Type: application/json` und diesen Headern:

| Header | Inhalt |
|---|---|
| `X-Blossom-Event` | `thread.call` |
| `X-Blossom-Delivery` | ID des Rufs |
| `X-Blossom-Timestamp` | Unix-Sekunden |
| `X-Blossom-Signature` | `sha256=` + HMAC-SHA256 (hex) über `<Timestamp>.<Body>` mit dem Geheimnis |

Der Body enthält nur Kennungen, nie Text aus dem Thread:

```json
{"event":"thread.call","call_id":"…","thread_id":"…","workspace_id":"…","workspace":"slug-des-teams","message_id":"…","agent":"Claude","called_at":1798153075000}
```

Gewertet wird ein Status 2xx. Sonst versucht Blossom es nach 5 und nach 30 Sekunden noch einmal (insgesamt drei Versuche). Das Ergebnis steht im Thread („Meldung zugestellt“ oder „nicht zugestellt“). Es gibt keine weitere Wiederholung und keine Warteschlange über einen Neustart hinweg: Wer die Meldung verpasst, kann den Agenten von Hand starten, die Anfrage bleibt in `inbox`.

## Empfänger prüfen

Prüfe immer die Signatur und den Zeitstempel (höchstens 5 Minuten alt), und starte den Agenten erst danach. Beispiel in Python:

```python
import hashlib, hmac, json, time
from http.server import BaseHTTPRequestHandler, HTTPServer

SECRET = b"…Geheimnis aus Blossom…"

class Hook(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        ts = self.headers.get("X-Blossom-Timestamp", "0")
        want = "sha256=" + hmac.new(SECRET, ts.encode() + b"." + body, hashlib.sha256).hexdigest()
        ok = hmac.compare_digest(want, self.headers.get("X-Blossom-Signature", "")) and abs(time.time() - int(ts)) < 300
        self.send_response(200 if ok else 401)
        self.end_headers()
        if ok:
            call = json.loads(body)
            # Hier den Agenten starten, mit einer festen Anweisung, die keinen Thread-Text enthält:
            # "Prüfe `inbox` im Team <workspace> und bearbeite die Rufe." Der Agent holt den Auftrag selbst.
            print("Ruf", call["call_id"], "im Team", call["workspace"])

HTTPServer(("", 8099), Hook).serve_forever()
```

Wie der Agent startet, hängt vom Werkzeug ab (zum Beispiel ein Befehl auf deinem Rechner oder eine Routine, die sich per Webhook auslösen lässt). Das ist nicht Teil von Blossom und noch nicht mit einem bestimmten Dienst getestet.

## Sicherheit

- Die Meldung enthält keinen Text. Aufträge kommen nie über den Wecker, sondern der Agent holt sie mit seiner Verbindung (`inbox`, `get_thread`).
- Solange der Ruf offen ist, arbeitet der Agent nur im Team des Rufs (Persönliches und andere Teams sind gesperrt).
- Ruft ein anderes Mitglied, bestätigt zuerst der Besitzer (Standard „Nur ich“). Erst dann geht die Meldung hinaus.
- Der Server fragt nur öffentliche Adressen an, ohne Umgebungs-Proxy und ohne Weiterleitungen (wie bei verbundenen Servern, ADR 0030). Das Geheimnis liegt verschlüsselt in der Datenbank (Schlüssel `remote.key`, im Backup).
- Die Adresse wird in der Liste angezeigt und kann in Logs des Empfängers landen. Lege kein Token und kein Geheimnis in die URL (auch nicht als Query), sondern prüfe die Signatur.
- Wird die Verbindung widerrufen, löscht Blossom Adresse und Geheimnis. Ohne Freigabe für das Team des Rufs geht nichts hinaus. Es warten höchstens 256 Aufträge, weitere gelten als fehlgeschlagen (sichtbar im Thread).
