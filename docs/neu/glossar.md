# Glossar für die Oberflächentexte

Gilt für Web und Android. Im Web stehen alle Texte in `web/src/neu/texte/`, eine Datei je Bereich.

## Begriffe

| Was | Wort | Hinweis |
|---|---|---|
| Ein gespeichertes Stück, egal ob vom Nutzer oder von einem Agenten | **Eintrag** | Nicht „Notiz“ und nicht „Wissen“. Wer ihn angelegt hat, steht als Marke am Eintrag (Du, Name des Agenten). |
| Die großen Farbflächen | **Feld**, Mehrzahl **Felder** | Nicht „Hauptthema“, nicht „Bereich“. Darunter liegen **Themen**. |
| Eintrag ohne Feld | **nicht zugeordnet** | Nicht „unsortiert“, nicht „Sonstiges“. |
| Eintrag ablegen | **Speichern** | Nicht „Merken“. Ziel und Text lassen sich danach ändern. |
| Eintrag entfernen | **Löschen** | Mit Papierkorb, Rückgängig bleibt möglich. Nicht „Vergessen“. |
| Doppelte, widersprüchliche und veraltete Einträge prüfen | **Pflege** | Nicht „Aufräumen“. Ein einzelner Fund heißt **Hinweis**, ohne Zusammenhang „Pflege-Hinweis“. |
| Umschalter privat und Team | **Persönlich** und der **Teamname** | „Workspace“ steht nur in Code und Spec. |

## Weitere feste Wörter

| Statt | Immer |
|---|---|
| Dublette | **Duplikat** |
| Merge | **Zusammenführen**, „Vorschlag zum Zusammenführen“ |
| Konfig, Konfiguration | **Einstellungen**, die Datei heißt `blossom.toml` |
| Herkunft | **Quelle** |
| Verwaist, isoliert | **Ohne Verbindung** |
| Setup, Ersteinrichtung | **Einrichtung**, „Einrichtungs-Token“ |
| Älter, Neuer | **Älterer Eintrag**, **Neuerer Eintrag** |
| Sektion | **Abschnitt** |
| Agent-Wissen | nur als Filter für die Quelle, wenn nötig |

## Ton

Sachlich, kurz, du-Form.

- Fehler: „{Aktion} fehlgeschlagen: {Grund}“, z. B. „Speichern fehlgeschlagen: keine Verbindung“.
- Laufende Aktion: „Speichert …“, „Löscht …“, „Stellt wieder her …“, nie als Befehl.
- Nach dem Speichern: „Gespeichert. Falsches Feld? …“
- Bestätigung: „Eintrag löschen?“ und ein Satz, was danach passiert. Kein „wirklich“.
- Konflikt: „Wurde inzwischen geändert, die Ansicht ist neu geladen.“ Der Zusatz „(z. B. von einem Agenten oder vom Handy)“ steht nur beim Bearbeiten.
- Keine Kürzel, internen Namen oder Großbuchstaben als Stilmittel.
- Sagen, was sich ändert, statt zu umschreiben.
- Kein Gedankenstrich als Satzzeichen, Zahlen mit Leerzeichen vor %.

Die englische Fassung folgt denselben Regeln: Entry, Field, Topic, not assigned, Save, Delete, Maintenance, Personal.
