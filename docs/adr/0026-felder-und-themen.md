# 0026: Neue Oberfläche mit Feldern und Themen

- Status: vorgeschlagen
- Datum: 2026-12-22

Ersetzt Teile von [ADR 0007 (Android-App)](0007-android-app.md), [ADR 0007 (Graph mit fester Ansicht)](0007-graph-feste-ansicht.md) und [ADR 0017](0017-verschachtelte-themen.md), siehe „Verhältnis zu älteren ADRs“.

## Kontext

Die Oberfläche ist ein Editor mit Ordnerbaum und 3D-Graph. Die meisten Einträge schreiben aber Agenten; der Nutzer schlägt vor allem nach und korrigiert, oft am Handy. Dafür entsteht eine neue Oberfläche: große Farbflächen (**Felder**), die sich in einem **Punkt** treffen, darunter **Themen**.

Jeder Merge auf `main` geht live. Der Umbau muss deshalb neben der alten Oberfläche laufen, und die vorherige Serverversion muss auf derselben Datenbank weiterarbeiten können. Heute verweigert der Server aber den Start, sobald `PRAGMA user_version` höher ist, als er kennt (`StoreError::SchemaTooNew`). Jede normale Migration, auch eine rein hinzufügende, verhindert damit einen Rollback ohne Snapshot.

## Entscheidung

### 1. Feld und Thema statt Ordner

- Es gibt genau zwei Ebenen: **Feld** (Hauptwort wie „Arbeit“) und **Thema**. Ein Eintrag liegt in einem Thema oder direkt in einem Feld.
- „Eintrag“ meint in der Oberfläche Notizen und Agent-Wissen gleichermaßen. In der Datenbank bleiben `note` und `knowledge` getrennt.
- Der Ordnerpfad (`note.path`) bleibt für Export, alte Clients und Rollback erhalten. Einsortieren und Verschieben in der neuen Oberfläche ändern ihn nicht. Neue Notizen ohne Pfad bekommen `<Feld>/<Thema>/<Titel>.md`.

### 2. Felder

- Felder stehen als `[[ui.fields]]` in der Einstellungs-Datei (ADR 0012), in der Reihenfolge um den Punkt. Die `id` ändert sich nie, Name und Farbe sind frei.
- Die Anzahl ist frei: mindestens 1, empfohlen bis 8, ab 9 zeigt die Oberfläche einen Hinweis. Mehr als 12 lehnt der Server ab.
- Ein Feld lässt sich erst entfernen, wenn weder Themen noch Einträge darin liegen, auch nicht über das Ersetzen der ganzen Datei.
- Felder legt nur der Nutzer an, ändert und entfernt sie. Agenten dürfen Themen anlegen.
- Felder gehören zum Workspace. Im persönlichen Workspace kommen sie aus der Datei des Nutzers. Ein Team bekommt einen eigenen Satz, gespeichert je Workspace und geändert von Team-Admins; das folgt mit dem Paket W4.

### 3. Themen

- Ein Thema ist eine Entität. Das Feld steht in einer eigenen Zuordnung Thema → Feld-ID, damit das Umbenennen eines Felds nichts verschiebt.
- Die Kante `part_of` (ADR 0017) bleibt die Eingabe für Agenten: `link(Thema, Feldname, "part_of")` ordnet ein Thema einem Feld zu. Zeigt `part_of` auf ein anderes Thema, gilt dessen Feld.
- Umbenennen, Verschieben und Zusammenlegen eines Themas erzeugen Revision und Audit und prüfen `version`.

### 4. Zuordnung der Einträge

Eine eigene Tabelle hält je Eintrag entweder ein Thema oder direkt ein Feld, nie beides, und die Herkunft der Zuordnung: `user`, `agent`, `rule`, `suggested` oder `derived`.

- Automatik ändert nie eine Zuordnung mit Herkunft `user` oder `agent`.
- Beim Speichern gilt die Reihenfolge: ausdrückliches Ziel, feste Regel, Vorschlag aus Embeddings (nur über der Schwelle), sonst **nicht zugeordnet**.
- Nicht zugeordnete Einträge bleiben auffindbar. Die API nennt ihre Zahl, die Oberfläche bietet das Einsortieren an.
- Feste Regeln („alles mit ‚Zelt‘ in dieses Thema“) legt nur der Nutzer an.

### 5. Ableitung aus dem Bestand

Für jeden Eintrag ohne Zuordnung, mit Herkunft `derived`:

**Notizen**, aus den Ordnern des Pfads ohne den Dateinamen. Verglichen wird ohne Groß-/Kleinschreibung und ohne vorangestellte Nummern (`01-`, `2_`).

1. Das erste Segment, das Name oder ID eines Felds ist, bestimmt das Feld.
2. Das letzte sinnvolle Segment dahinter ist das Thema. Nicht sinnvoll sind reine Zahlen und Datumsangaben sowie `Inbox`.
3. Bleibt dahinter nichts übrig, liegt der Eintrag direkt im Feld.
4. Passt kein Segment zu einem Feld, gilt das letzte sinnvolle Segment als Thema, sofern eine gleichnamige Entität über `part_of` zu einem Feld führt.
5. Sonst bleibt der Eintrag nicht zugeordnet.

| Pfad | Felder | Ergebnis |
|---|---|---|
| `Projekte/Garten/01-Beete/Plan.md` | Projekte | Feld Projekte, Thema Beete |
| `Projekte/Idee.md` | Projekte | direkt im Feld Projekte |
| `Archiv/Reisen/2025/Packliste.md` | Reisen | direkt im Feld Reisen |
| `Inbox/Zettel.md` | Reisen | nicht zugeordnet |

**Agent-Wissen** hat keinen Pfad. Hier zählen die erwähnten Entitäten, die über `part_of` zu einem Feld führen. Ist das Ergebnis eindeutig, gilt es, sonst bleibt der Eintrag nicht zugeordnet.

Die Ableitung ist wiederholbar. Sie läuft beim Start für Einträge ohne Zuordnung und nach einer Änderung der Felder erneut für `derived` und nicht zugeordnete. So werden auch Einträge erfasst, die eine ältere Serverversion nach einem Rollback geschrieben hat.

### 6. Hinzufügende Schemaänderungen ohne neue Schema-Version

- Schemaänderungen für die neue Oberfläche legen **nur neue Tabellen und Indizes** an und verändern keine bestehende Tabelle.
- Sie stehen in einer eigenen Liste und werden in einer Tabelle `schema_addition` (Name, Zeitpunkt) vermerkt. `user_version` bleibt unverändert, die vorherige Version startet also weiter.
- Sie laufen nach den normalen Migrationen, je in einer Transaktion, und werden nie geändert, nur angehängt.
- Neue Tabellen haben keine Fremdschlüssel und Trigger, an denen Schreibzugriffe einer älteren Version scheitern könnten. Verweise, die eine ältere Version ungültig gemacht hat (z. B. durch das Zusammenführen von Entitäten), repariert der Server beim nächsten Start.
- Änderungen, die eine ältere Version nicht verträgt, bleiben normale Migrationen mit neuer `user_version`.

Verworfen: neue Spalten in `note` und `knowledge` über normale Migrationen (Rollback nur mit Snapshot und Datenverlust) und ein Aufweichen der Prüfung `SchemaTooNew` (wirkt erst für Versionen, die es schon enthalten).

### 7. Einträge von Agenten gelten sofort

Es gibt keine Freigabeliste. Was ein Agent speichert oder ändert, gilt sofort und ist für den Nutzer **neu**, bis er es gelesen hat. „Gelesen“ wird je Nutzer und Eintrag mit der gelesenen `version` gespeichert; ändert ein Agent den Eintrag danach, ist er wieder neu. Bestand vor der Einführung gilt als gelesen.

### 8. Kein 3D-Graph

Die neue Oberfläche hat keinen Graphen, Verbindungen stehen als Wörter im Text. Die Graph-Endpunkte und Analyse-Werkzeuge für Agenten (ADR 0009) bleiben. Alte Oberfläche und Graph bleiben bis zum Umstieg unverändert.

### 9. Android komplett nativ

Die neue Android-App bettet keine Webseiten ein. Felder, Farben und Bewegungen kommen vom Server und gelten für Web und Android gemeinsam; je Gerät überschreibbar sind nur die Seite des Punkts und die Schriften.

### 10. Neben der alten Oberfläche

Die neue Oberfläche liegt unter `/neu` hinter der Einstellung `ui.neu_enabled` (Standard aus). Solange sie aus ist, gibt es keinen Link dorthin und die Adresse ist nicht erreichbar.

## Verhältnis zu älteren ADRs

| ADR | Ersetzt | Bleibt |
|---|---|---|
| 0007 Android-App | Graph und Statistik als WebView | Anmeldung, Scopes, schlanker Aufbau |
| 0007 Graph mit fester Ansicht | gilt nur noch für die alte Oberfläche | bis zum Umstieg unverändert |
| 0017 Verschachtelte Themen | abgeleitete Oberthemen und Tiefe 3 für die neue Oberfläche | `part_of`, `GET /graph` |
| 0012 Einstellungs-Datei | „keine Werte pro Gerät“ für Punktseite und Schriften | alles andere; die Datei erlaubt zusätzlich Listen von Blöcken |

## Konsequenzen

- Ein Rollback auf die vorherige Version geht ohne Snapshot. Das prüft `deploy/ops/rollback-probe.sh` bei jedem Server-PR mit Schemaänderung.
- Zuordnungen brauchen einen Join statt einer Spalte. Bei der erwarteten Datenmenge ist das unkritisch; das Effizienz-Budget (Spec §6) gilt weiter.
- Verschieben in der neuen Oberfläche ändert den Pfad nicht. Alte und neue Oberfläche können denselben Eintrag deshalb bis zum Umstieg an verschiedenen Orten zeigen.
- Eine ältere Version kennt `[[ui.fields]]` nicht. Sie liest die Datei weiter und meldet den Block als Warnung.
- Bestandseinträge ohne passenden Ordner müssen einmal einsortiert werden.
- Spec: §2 (D8, D9), §7, §14, §14a (neu), §15 und §17.
