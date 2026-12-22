# API-Vertrag der neuen Oberfläche

Verbindlich für Server, Web und Android. Entscheidungen: [ADR 0026](../adr/0026-felder-und-themen.md). Typen: [`api-typen.ts`](../../web/src/neu/api-typen.ts) und [`Vertrag.kt`](android/Vertrag.kt). Beispiele: [`beispiele/`](beispiele). Einstellungen: [konfiguration.md](konfiguration.md).

Änderungen macht nur der Kern, in einem eigenen PR und in beiden Typdateien.

## Allgemeines

- Alles liegt unter `/api/v1`. Anmeldung wie bisher: Session-Cookie mit CSRF-Token (Web) oder Bearer-Token (Android, Agenten).
- Alle Endpunkte hier außer `/settings` arbeiten im Workspace aus dem Header `X-Workspace` (ID oder Slug, ohne Header der persönliche). Ein fremder Workspace ist 404.
- IDs sind UUIDv7, Zeiten Unix-Millisekunden (UTC), Bezeichner englisch in `snake_case`.
- Clients ignorieren unbekannte Schlüssel in Antworten. Der Server lehnt unbekannte Schlüssel in Anfragen mit 422 ab.
- Rechte: Notizen brauchen `notes:read` oder `notes:write`, Agent-Wissen `knowledge:read` oder `knowledge:write`. Fehlt eines davon, enthalten Listen und Zahlen nur den anderen Teil.
- **Nur Nutzer** heißt: Agenten bekommen 403. Web und Android zählen als Nutzer.

### Seiten

Listen antworten mit `items`, `total` und `next_cursor`. Die nächste Seite kommt mit `?cursor=<next_cursor>` und sonst gleichen Parametern, `null` heißt Ende. `limit` ist 50, höchstens 200. Der Cursor ist nicht zu deuten; ein ungültiger ergibt 422.

### Versionen

Einträge, Themen und Regeln tragen `version`. Schreibende Anfragen nennen die Version, die der Client gesehen hat. Ist sie veraltet, kommt 409 `conflict` und nichts wird geändert. Ohne `version` prüft der Server nicht; Clients mit Oberfläche schicken sie immer mit.

### Fehler

```json
{ "error": "conflict", "message": "version conflict", "current_version": 5 }
```

| Status | `error` | Bedeutung | Zusätzlich |
|---|---|---|---|
| 401 | `unauthorized` | nicht angemeldet | |
| 403 | `forbidden` | Recht fehlt oder nur für Nutzer | |
| 404 | `not_found` | unbekannt, gelöscht oder fremder Workspace | |
| 409 | `conflict` | Version veraltet oder ID vergeben | `current_version`, bei Sammel-Anfragen `conflicts` ([Beispiel](beispiele/error-conflicts.json)) |
| 409 | `field_not_empty` | Feld enthält noch Themen oder Einträge | `blocked_by` ([Beispiel](beispiele/error-field-not-empty.json)) |
| 409 | `topic_exists` | Name im Feld schon vergeben | `existing` ([Beispiel](beispiele/error-topic-exists.json)) |
| 409 | `ambiguous` | Name passt auf mehrere Themen oder Entitäten | `candidates` ([Beispiel](beispiele/error-ambiguous.json)) |
| 409 | `topic_not_empty` | Thema enthält noch Einträge | `blocked_by` |
| 422 | `invalid` | Anfrage ungültig, `message` nennt alle Probleme | |
| 429 | `rate_limited` | zu viele Anfragen | |
| 500 | `internal` | Fehler im Server | |

`message` ist Englisch und fürs Protokoll. Die Oberfläche zeigt eigene Texte nach dem Glossar.

## Endpunkte

| Methode | Pfad | Zweck | Beispiel |
|---|---|---|---|
| GET | `/fields` | Felder mit Themen, Zahlen, Gewicht und Farbtönen | [fields](beispiele/fields.json) |
| GET | `/entries` | Einträge auflisten | [entries](beispiele/entries.json), [nicht zugeordnet](beispiele/entries-unassigned.json) |
| POST | `/entries` | Eintrag speichern | [Anfrage](beispiele/entry-new.json), [Antwort](beispiele/entry-saved.json) |
| GET | `/entries/{kind}/{id}` | Ein Eintrag mit Text und Verbindungen | [entry](beispiele/entry.json) |
| POST | `/entries/read` | Als gelesen markieren | [Anfrage](beispiele/entries-read.json) |
| POST | `/entries/suggest` | Ziel für einen Text vorschlagen | [Antwort](beispiele/suggest.json) |
| POST | `/entries/assign` | Einen oder mehrere Einträge zuordnen | [Anfrage](beispiele/assign-request.json), [Antwort](beispiele/assign-response.json) |
| GET | `/search/fields` | Suche, Treffer je Feld | [search](beispiele/search.json) |
| POST | `/topics` | Thema anlegen | [topic](beispiele/topic.json) |
| PATCH, DELETE | `/topics/{id}` | Thema umbenennen, verschieben, entfernen | |
| POST | `/topics/{id}/merge` | Thema in ein anderes überführen | |
| GET, POST | `/rules` | Feste Regeln auflisten, anlegen | [rule](beispiele/rule-saved.json) |
| PATCH, DELETE | `/rules/{id}` | Regel ändern, löschen | |
| GET, PATCH | `/settings` | Einstellungen, erweitert | [settings](beispiele/settings.json) |

Ändern, Löschen, frühere Fassungen und Wiederherstellen eines Eintrags laufen weiter über `/notes/{id}` und `/knowledge/{id}`. `kind` und `id` eines Eintrags passen dort direkt.

### Felder

`GET /fields` liefert die Felder in der Reihenfolge um den Punkt.

- `tones` sind fertig gerechnete Farben für Tag und Abend, jeweils normal und für große Flächen, dazu die Textfarben. Clients rechnen sie nicht selbst nach; nur die Vorschau in den Einstellungen darf das.
- `usage` liegt zwischen 0,5 und 1,5: `0,5 + min(1, Anteil × Anzahl der Felder / 2)`. Der Anteil zählt je Feld die in den letzten 30 Tagen geöffneten Einträge plus die neuen. Ohne Daten ist er 1.
- Das wirksame Gewicht ist `weight_day` oder `weight_evening` mal `usage`. Mindestgrößen und Form rechnet die Engine im Client.
- `unassigned` nennt die nicht zugeordneten Einträge. Bei `entries: 0` zeigt die Oberfläche keinen Hinweis am Punkt.
- Einträge, deren Feld in den Einstellungen fehlt, zählen als nicht zugeordnet, bis das Feld wieder da ist.
- Felder werden über [`PATCH /settings`](konfiguration.md) angelegt, geändert und entfernt.
- Annahmen der Umsetzung: Ohne geöffnete oder neue Einträge ist `usage` 1 (gleicher Anteil für alle). `tones` rechnet mit `calm = 100`, bis `ui.colors.calm` im Server steht. Teams haben bis W4 keine eigene Datei und zeigen die fünf Startfelder.
- Eintragszahlen zählen nicht gelöschte Einträge, die der Aufrufer lesen darf (`notes:read`, `knowledge:read`). Neu ist ein Eintrag, dessen aktuelle Version ein Agent geschrieben hat (oder ein neu importierter) und die der Nutzer nicht gelesen hat. Was vor der Einführung zuletzt geändert wurde, gilt als gelesen.

Die vorhandenen Metriken kennen keinen Eintrag. Deshalb zählt das Öffnen über `POST /entries/read`.

### Einträge auflisten

`GET /entries` mit `field`, `topic`, `unassigned=true`, `new=true`, `deleted=true` (Papierkorb), `limit`, `cursor`. Filter gelten zusammen; `unassigned` mit `field` oder `topic` ist 422. Neueste Änderung zuerst.

`suggestion` steht nur an nicht zugeordneten Einträgen, wenn es einen Vorschlag gibt. Das ist auch der Fall, wenn er unter der Schwelle fürs automatische Einsortieren liegt.

### Lesen

`is_new` ist wahr, wenn ein Agent oder Import den Eintrag nach der zuletzt gelesenen Version angelegt oder geändert hat. Eigene Änderungen machen einen Eintrag nie neu.

`GET /entries/{kind}/{id}` markiert nichts, damit Vorabladen möglich ist. Der Client ruft `POST /entries/read` auf, sobald der Text zu sehen ist: höchstens 200 Einträge, Antwort 204. Eine ältere `version` als die gemerkte ändert nichts. Unbekannte Einträge werden übergangen.

### Speichern

`POST /entries` legt eine Notiz an und antwortet 201.

- Mit `target` liegt der Eintrag dort (`origin: user`).
- Ohne `target` gilt: feste Regel, Thema, Embedding über der Schwelle, sonst `placement: null`. Gespeichert wird in jedem Fall sofort.
- Ist das Embedding noch nicht fertig, ist `placement` zunächst `null` und wird nachgetragen. Der Client lädt den Eintrag beim nächsten `focus` neu, ein Ereignis dafür gibt es nicht.
- `alternatives` füllt „Lieber …“ nach dem Speichern.
- Eine schon vergebene `id` ergibt 409. Für die Offline-Warteschlange heißt das: schon angekommen.

`POST /entries/suggest` liefert dieselbe Entscheidung beim Tippen, ohne etwas zu speichern. Clients warten 300 ms nach der letzten Taste.

### Zuordnen

`POST /entries/assign` nimmt bis zu 200 Einträge und ist eine Transaktion: alle oder keiner.

- `target` gilt für alle, ein `target` am Eintrag geht vor. So lassen sich mehrere Vorschläge auf einmal übernehmen. Fehlt beides, ist das 422.
- Ein Ziel hat genau eine Form: `{"topic": id}`, `{"field": id}` oder `{"field": id, "new_topic": name}`. Gibt es das Thema im Feld schon, wird es benutzt.
- `null` löst die Zuordnung.
- Jede Zuordnung durch Nutzer oder Agent erhöht `version` und erzeugt Revision und Audit. Automatisches Einsortieren erhöht `version` nicht und steht nur im Audit.
- Der Ordnerpfad bleibt unverändert.
- `undo` ist eine fertige Anfrage für „Rückgängig“.
- `rule_offer` ist ein Angebot für eine feste Regel oder `null`. Anlegen muss sie der Nutzer.

### Suche

`GET /search/fields?q=…` mit `per_field` (5, höchstens 20) und `include_expired`. Gesucht wird wie in `/search`, nach Wörtern und Bedeutung.

- `groups` enthält nur Felder mit Treffern, das stärkste zuerst. `share` verteilt die Fläche.
- Treffer ohne Zuordnung stehen in einer letzten Gruppe mit `field: null` und `share: 0`. Sie zählen beim besten Treffer mit.
- `best` ist der beste Treffer mit ganzem Text.
- Code kommt wie bisher aus `/code-graphs/symbols`, passende Einstellungen findet der Client im Schema.

### Themen

- Namen sind 1 bis 60 Zeichen lang und je Feld eindeutig, ohne Groß-/Kleinschreibung. Dasselbe Wort darf in zwei Feldern vorkommen.
- `POST /topics` antwortet 201. Agenten dürfen Themen ohne Rückfrage anlegen, umbenennen, verschieben und zusammenlegen.
- Jede Änderung an einem Thema durch Nutzer oder Agent erzeugt Revision und Audit-Eintrag, auch Anlegen, Zusammenlegen und Löschen.
- `PATCH` mit `name`, `field` oder beidem. Alle Einträge ziehen mit, ihre `version` bleibt gleich. Gibt es den Namen im Ziel schon, kommt 409 `topic_exists`; die Oberfläche bietet dann das Zusammenlegen an.
- `POST /topics/{id}/merge` mit `into` verschiebt alle Einträge und Regeln, entfernt das Thema und antwortet mit dem Ziel.
- `DELETE /topics/{id}?version=` geht nur bei leeren Themen, Antwort 204. Leere Themen zeigt die Oberfläche nicht als Fläche.

### Mehrdeutige Namen

Derselbe Themenname darf in mehreren Feldern vorkommen. Der Server rät deshalb nie, welches gemeint ist:

1. Eine ID gilt immer.
2. Ein Name mit Feld gilt in diesem Feld.
3. Ein Name ohne Feld gilt nur, wenn er genau einmal vorkommt. Der eigentliche Name geht dabei vor Aliasnamen.
4. Sonst kommt 409 `ambiguous` und nichts wird geändert. `candidates` nennt ID, Name, Art und Feld aller Treffer, der Aufrufer wiederholt mit einer ID.

REST nimmt Themen nur als ID oder als Name im Feld (`new_topic`) an. Die Regel betrifft also vor allem MCP und alle vorhandenen Stellen, die Entitäten per Name suchen: `link`, `get_entity`, `delete_entity`, Pfad- und Graph-Abfragen sowie `entities` beim Speichern von Notizen und Wissen. Einträge in `entities` nehmen dafür zusätzlich `id` oder `field`.

- `link(Thema, Feld, "part_of")` verschiebt ein eindeutig benanntes Thema in das Feld. Kommt der Name mehrfach vor, braucht `link` die ID. Ein zweites Thema mit gleichem Namen entsteht nur über `POST /topics` oder über `field` und `topic` beim Speichern, nie über `link`.
- Läuft die Suche ohne Aufrufer, der nachfragen könnte (Import von Code, Erkennung von Namen im Text), bleibt ein mehrdeutiger Name unverknüpft.

Heute nimmt die Namenssuche bei mehreren Treffern die älteste Entität. Das ändert S1a, bevor gleichnamige Themen angelegt werden können. Vorhandene Daten sind nicht betroffen: Bisher legt der Server keinen Namen doppelt an.

### Feste Regeln

Nur Nutzer legen Regeln an, ändern und löschen sie. Lesen darf jeder mit `notes:read`.

- Eine Regel hat 1 bis 20 Wörter. Eines genügt, verglichen werden ganze Wörter ohne Groß-/Kleinschreibung in Titel und Text.
- Passen mehrere Regeln, gewinnt das längste passende Wort, dann die ältere Regel.
- Beim Anlegen und Ändern gilt die Regel sofort für alle Einträge, die weder Nutzer noch Agent zugeordnet haben. `assigned` nennt ihre Zahl.
- Eine gelöschte Regel lässt vorhandene Zuordnungen stehen.

## MCP

Dieselbe Service-Schicht, neue Tools:

| Tool | Entspricht |
|---|---|
| `list_fields()` | `GET /fields`, ohne Farben |
| `suggest_target(text, title?)` | `POST /entries/suggest` |
| `assign_entries(items, target)` | `POST /entries/assign` |
| `update_topic(topic, in_field?, name?, field?, version?)` | `PATCH /topics/{id}`; `in_field` ist das heutige Feld, `field` das neue |
| `merge_topics(from, into, from_field?, into_field?, version?)` | `POST /topics/{id}/merge` |

`create_note` und `add_knowledge` bekommen optional `field` und `topic` (Namen oder IDs). Ein unbekanntes Thema wird angelegt, ein unbekanntes Feld ist ein Fehler, der die vorhandenen Felder nennt. Ein Thema, das es noch nicht gibt, braucht `field`. Für alle Namen gilt „Mehrdeutige Namen“. Inhalte mit `author.kind = import` sind wie bisher als Daten gekennzeichnet.

## Später

Noch nicht festgelegt, kommt mit S1b. Pfade sind reserviert, Clients bauen noch nicht darauf.

| Thema | Vorgesehen |
|---|---|
| Rechte je Agent | `GET, PUT /clients/{id}/rights`: lesen, speichern, löschen, einstellen und sichtbare Felder; nur Nutzer |
| Sperre für eigene Änderungen | `locked` am Eintrag, neuer Fehlercode für Agenten |
| Verlauf der Einstellungen | `GET /settings/history`, `POST /settings/history/{version}/undo` |
| Eigene Schriften | `GET, POST /fonts`, `DELETE /fonts/{id}` |
| Felder je Team (W4) | eigener Satz je Workspace; bis dahin zeigt `GET /fields` in Teams die fünf Startfelder |
