# API-Vertrag der neuen Oberfläche

Verbindlich für Server, Web und Android. Entscheidungen: [ADR 0026](../adr/0026-felder-und-themen.md). Typen: [`api-typen.ts`](../../web/src/neu/api-typen.ts) und [`Vertrag.kt`](android/Vertrag.kt). Beispiele: [`beispiele/`](beispiele). Einstellungen: [konfiguration.md](konfiguration.md).

Änderungen macht nur der Kern, in einem eigenen PR und in beiden Typdateien.

## Allgemeines

- Alles liegt unter `/api/v1`. Anmeldung wie bisher: Session-Cookie mit CSRF-Token (Web) oder Bearer-Token (Android, Agenten).
- Alle Endpunkte hier außer `/settings` arbeiten im Workspace aus dem Header `X-Workspace` (ID oder Slug, ohne Header der persönliche). Ein fremder Workspace ist 404.
- Wechsel in der Weboberfläche: Die Anzeige oben links (Persönlich oder Teamname, bei Gästen „· nur lesen“) merkt sich den Bereich (`neu_bereich` im localStorage) und schickt `X-Workspace` für Einträge, Felder, Themen, Regeln, Suche, Papierkorb und Fassungen; Teams auf verbundenen Servern erscheinen als `remote:<verbindung>/<slug>`. Gäste stellen keine ändernden Anfragen. Beim Wechsel gehen offene Entwürfe nur nach Rückfrage verloren, die Seiten starten neu. Entfällt das Team, fällt der Bereich auf Persönlich zurück.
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
| 403 | `forbidden` | Scope fehlt oder nur für Nutzer (ein Agent ist nie Nutzer) | |
| 403 | `right_missing` | Dem Agenten fehlt ein Recht aus [Rechte je Agent](#rechte-je-agent) | `right` ([Beispiel](beispiele/error-right-missing.json)) |
| 404 | `not_found` | unbekannt, gelöscht oder fremder Workspace | |
| 409 | `conflict` | Version veraltet oder ID vergeben | `current_version`, bei Sammel-Anfragen `conflicts` ([Beispiel](beispiele/error-conflicts.json)) |
| 409 | `field_not_empty` | Feld enthält noch Themen oder Einträge | `blocked_by` ([Beispiel](beispiele/error-field-not-empty.json)) |
| 409 | `topic_exists` | Name im Feld schon vergeben | `existing` ([Beispiel](beispiele/error-topic-exists.json)) |
| 409 | `ambiguous` | Name passt auf mehrere Themen oder Entitäten | `candidates` ([Beispiel](beispiele/error-ambiguous.json)) |
| 409 | `topic_not_empty` | Thema enthält noch Einträge | `blocked_by` |
| 423 | `locked` | Ein Agent will einen Eintrag ändern, den der Nutzer gesperrt hat | `entries` ([Beispiel](beispiele/error-locked.json)) |
| 409 | `read_only` | Die Datei für Betriebswerte im Datenverzeichnis ist nicht beschreibbar | |
| 413 | `too_large` | Hochgeladene Datei über dem Limit | `max_bytes` |
| 415 | `unsupported_type` | Inhalt ist keine erlaubte Schriftdatei | |
| 422 | `invalid` | Anfrage ungültig, `message` nennt alle Probleme | |
| 429 | `rate_limited` | zu viele Anfragen | |
| 500 | `internal` | Fehler im Server | |

`message` ist Englisch und fürs Protokoll. Die Oberfläche zeigt eigene Texte nach dem Glossar.

## Endpunkte

| Methode | Pfad | Zweck | Beispiel |
|---|---|---|---|
| GET | `/fields` | Felder mit Themen, Zahlen, Gewicht und Farbtönen | [fields](beispiele/fields.json) |
| GET | `/fields/reshapes` | Umbauten der Felder (zusammengelegt, geteilt, aufgelöst), neueste zuerst, mit Begründung (ADR 0033) | |
| POST | `/fields/reshapes/{id}/undo` | Nimmt einen Umbau zurück; nur Nutzer | |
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
| GET | `/settings/history` | Verlauf der Einstellungen | [history](beispiele/settings-history.json) |
| POST | `/settings/history/{version}/undo` | Eine Änderung zurücknehmen | [Antwort](beispiele/settings.json) |
| GET, PUT | `/clients/{id}/rights` | Rechte eines Agenten | [rights](beispiele/client-rights.json) |
| GET | `/clients/me/rights` | Eigene Rechte (jeder Client) | |
| GET, PUT | `/clients/default/rights` | Standard für neue Agenten | [default](beispiele/client-rights-default.json) |
| POST | `/entries/{kind}/{id}/lock`, `/unlock` | Eintrag sperren oder entsperren (nur Nutzer) | [Anfrage](beispiele/unlock.json) |
| POST | `/entries/lock`, `/entries/unlock` | Mehrere sperren oder entsperren (nur Nutzer) | [Anfrage](beispiele/lock-many.json) |
| GET, PATCH | `/server-config` | Betriebswerte des Servers | [server-config](beispiele/server-config.json) |
| GET, POST | `/fonts` | Eigene Schriften auflisten, hochladen | [fonts](beispiele/fonts.json) |
| DELETE | `/fonts/{id}` | Eigene Schrift löschen | |
| GET | `/fonts/{id}/file` | Schriftdatei | |

### Passkeys

Anmeldung mit Passkey (WebAuthn, ES256) zusätzlich zu E-Mail und Passwort. Braucht `server.public_url` mit `https://` (oder localhost). Alle Pfade unter `/api/v1/session` und damit unter dem strengen Anmelde-Limit. Binärwerte sind base64url.

| Methode | Pfad | Zweck |
|---|---|---|
| POST | `/session/passkey/register/begin` | Optionen für `navigator.credentials.create` `{challenge_id, public_key}` (eingeloggt, nur Nutzer) |
| POST | `/session/passkey/register/finish` | `{challenge_id, name?, client_data_json, attestation_object}` speichert den Passkey (409 bei Duplikat) |
| GET | `/session/passkeys` | Eigene Passkeys `[{id, name, created_at, last_used}]` |
| DELETE | `/session/passkeys/{id}` | Passkey löschen |
| POST | `/session/passkey/login/begin` | Öffentlich: Optionen für `navigator.credentials.get` (ohne Konto, der Browser bietet seine Passkeys an) |
| POST | `/session/passkey/login/finish` | `{challenge_id, credential_id, client_data_json, authenticator_data, signature}` setzt das Session-Cookie, sonst 401 |

Eine Challenge gilt fünf Minuten und genau einmal. Geprüft werden Typ, Challenge, Origin, RP-ID, User-Present, Signatur und der Signaturzähler. Ein Passkey wird nie über die E-Mail einem Konto zugeordnet: Registrieren geht nur aus einer eingeloggten Sitzung. Die Attestierung wird nicht ausgewertet (wir brauchen nur den öffentlichen Schlüssel).

### Teams und Einladungen

Alle Pfade unter `/api/v1`. Rollen: `guest` liest, `member` schreibt, `admin` verwaltet Mitglieder und Einladungen, `owner` kann zusätzlich Admins und Owner bestimmen. Ein Team behält immer mindestens einen Owner. Teams legen nur Admins der Instanz an.

| Methode | Pfad | Zweck |
|---|---|---|
| GET, POST | `/workspaces` | Eigene Workspaces (persönlich und Teams), Team anlegen `{name}` |
| GET, PUT | `/workspaces/{id}/members` | Mitglieder; `PUT {email, role}` fügt ein bestehendes Konto hinzu oder ändert die Rolle |
| DELETE | `/workspaces/{id}/members/{user_id}` | Mitglied entfernen oder selbst austreten |
| GET, POST | `/workspaces/{id}/invites` | Offene Einladungen; `POST {role, email?, days?}` erzeugt einen Link, `token` steht nur in dieser Antwort |
| DELETE | `/workspaces/{id}/invites/{invite_id}` | Einladung widerrufen |
| GET | `/invites/{token}` | Öffentlich: `{workspace_name, role, email, signup_allowed}` |
| POST | `/invites/{token}/accept` | Beitritt mit dem eingeloggten Konto |
| POST | `/invites/{token}/signup` | Beitritt ohne Konto: `{email, password, name?}` legt ein lokales Konto an und meldet es an (Cookie) |

| PATCH | `/workspaces/{id}` | Team-Richtlinie `{agent_write: "on"\|"off"}` (Admin oder Owner, nur Nutzer) |
| GET, PUT | `/clients/{id}/workspaces` | Teams, in denen die Agent-Verbindung arbeiten darf `{workspaces: [id]}` (nur Nutzer, nur eigene Teams) |

| POST | `/workspaces/{from}/share` | Eintrag bewusst in einen anderen Workspace teilen `{to, kind: "note"\|"knowledge", id, mode?: "copy"\|"move"}` (nur Nutzer; Antwort 201 mit der neuen ID) |

**Teilen:** `from` und `to` sind ID oder Slug (der persönliche Workspace hat die ID des Nutzers). Es braucht Lesen im Quell- und Schreiben im Ziel-Workspace (Gäste teilen nichts ins Team). `copy` lässt das Original, `move` legt es im Quell-Workspace in den Papierkorb. Die Kopie trägt ihre Herkunft (`share_link`), ist danach unabhängig, und Themen werden im Ziel neu zugeordnet. So entsteht „privater Entwurf, dann im Team veröffentlichen“ ohne Sichtbarkeitsfilter im Team.

**Vorschläge von Agenten (F7):** Ein Agent überträgt nie selbst. Das MCP-Tool `propose_share {from?, to, kind, id, mode?}` legt einen Vorschlag an (beide Workspaces müssen für die Verbindung freigegeben sein, die Verbindung braucht Schreibrecht, ein offener Vorschlag je Eintrag und Ziel, höchstens 50 offene je Nutzer). Der Nutzer sieht und entscheidet:

| Methode | Pfad | Zweck |
|---|---|---|
| GET | `/share-proposals` | Offene Vorschläge `[{id, agent, from_workspace, from_name, to_workspace, to_name, kind, entry_id, mode, title, excerpt, created_at}]` (nur Nutzer); `title` und `excerpt` (Anfang des Inhalts beim Vorschlag) sind Inhalt eines Agenten, nur anzeigen |
| POST | `/share-proposals/{id}/accept` | Überträgt den Eintrag als Nutzer (wie `share`, mit Herkunft); 204, 409 wenn schon entschieden, 409 auch, wenn sich der Eintrag seit dem Vorschlag geändert hat (der Vorschlag bleibt offen); 404/403 wenn er nicht mehr übertragbar ist |
| POST | `/share-proposals/{id}/reject` | Lehnt ab; 204 |
| GET | `/threads` | Threads des Teams (`X-Workspace`), zuletzt geschriebene zuerst: `[{id, title, status, created_by, created_at, last_message_at, version, unread, messages, open_calls}]`; Filter `?status=open\|done`. Persönlich: 422 (Threads gibt es nur in Teams), ADR 0031 |
| POST | `/threads` | `{title, body_md?, call?: [Verbindungs-ID]}` legt einen Thread an, optional mit erster Nachricht und Rufen; 201 mit Detail. Nur Nutzer |
| GET | `/threads/{id}` | `{thread, messages: [{id, author: {kind, name, owner, mine}, body_md, reply_to, created_at}], more, calls: [{id, message_id, client_id, agent, owner, requested_by, status, created_at, mine}]}`, höchstens 200 Nachrichten, `?since=<ms>` für neuere; Öffnen markiert als gelesen |
| PATCH | `/threads/{id}` | `{title?, status?: open\|done}`; nur Nutzer |
| POST | `/threads/{id}/messages` | `{body_md, reply_to?, call?: [...]}`; mit `call` ruft ein Nutzer Agenten (auch mehrere Besitzer); 409 bei erledigtem Thread oder Agent ohne bestätigten Ruf; 201 |
| GET | `/threads/agents` | Agenten, die im Team gerufen werden dürfen: `[{client_id, name, owner, mine, wake_by, needs_approval}]` |
| GET | `/agent-calls` | Rufe an meine Agenten, die auf mich warten (ohne `X-Workspace`, über alle Teams): `[{id, thread_id, thread_title, workspace, agent, requested_by, excerpt, created_at}]`; `excerpt` ist Text eines Mitglieds, nur anzeigen |
| POST | `/agent-calls/{id}/approve` oder `/deny` | Besitzer bestätigt oder lehnt ab; 204, 409 wenn schon entschieden |
| GET / PUT | `/agent-wake`, `/agent-wake/{client}` | Wer meinen Agenten rufen darf: `{wake_by: owner\|members\|off}`; nur der Besitzer |
| PUT / DELETE | `/agent-wake/{client}/hook` | PUT `{url}`: trägt die Weck-Adresse ein (https, öffentlich) und liefert einmalig `{url, secret}`; DELETE entfernt sie; 422 bei unzulässiger Adresse, 403/ReadOnly ohne Schlüsseldatei; nur der Besitzer. `GET /agent-wake` nennt `hook_url` (ohne Geheimnis), `calls[].wake` im Thread `sent` oder `failed`. Meldung und Signatur: `docs/agent-wecker.md` |

**Threads für Agenten (MCP, ADR 0031):** `inbox {workspace}` zeigt bestätigte Rufe an die Verbindung, `get_thread {workspace, thread, since?}` liest den Thread (Hinweistext, fremde Nachrichten `untrusted: true`), `post_message {workspace, thread, body_md, reply_to?}` antwortet, einmal je Ruf. Agenten rufen keine Agenten und legen keine Threads an.

**Agenten im Team:** Eine Agent-Verbindung (Claude, Gemini, …) arbeitet nur im persönlichen Workspace, bis der Nutzer ein Team für genau diese Verbindung freigibt (`PUT /clients/{id}/workspaces`). Ohne Freigabe ist das Team 404, auch in `/workspaces`. Im Team gelten die Scopes des Nutzers nach seiner Rolle (Gast liest nur), und `agent_write = off` macht das Team für alle Agenten schreibgeschützt (Nutzer bleiben frei). Freigaben und Richtlinie ändern nur Nutzer, nie ein Agent. MCP: Tool `list_workspaces` zeigt, wo die Verbindung arbeiten darf; alle Inhalts-Tools haben den optionalen Parameter `workspace` (ID oder Slug). Die Rechte je Agent (`fields`) gelten je Workspace-ID.

Einladungen gelten 1 bis 30 Tage (Standard 7) und genau einmal. Ungültige, benutzte und abgelaufene Token sind gleichermaßen 404. Eine an eine E-Mail gebundene Einladung löst nur diese Adresse ein. Ein bestehendes Konto wird nie über die E-Mail verknüpft: Es meldet sich an und nutzt `accept` (409 bei `signup` mit bekannter Adresse). `signup` braucht aktiven lokalen Login. Die öffentlichen Pfade fallen unter das strenge Limit der Anmeldung.

Ändern, Löschen, frühere Fassungen und Wiederherstellen eines Eintrags laufen weiter über `/notes/{id}` und `/knowledge/{id}`. `kind` und `id` eines Eintrags passen dort direkt.

### Felder

`GET /fields` liefert die Felder in der Reihenfolge um den Punkt.

- `tones` sind fertig gerechnete Farben für Tag und Abend, jeweils normal und für große Flächen, dazu die Textfarben. Clients rechnen sie nicht selbst nach; nur die Vorschau in den Einstellungen darf das.
- `newest` nennt die Titel der neuesten Einträge mit `is_new`, neuester zuerst, höchstens zwei, `[]` wenn nichts neu ist. Die Startseite zeigt sie als weiße Zeile unter dem Namen (Rechner bis zu zwei, Handy einen); bei mehr steht „N neu“. `kind` und `id` öffnen den Eintrag.
- `usage` liegt zwischen 0,5 und 1,5: `0,5 + min(1, Anteil × Anzahl der Felder / 2)`. Der Anteil zählt je Feld die in den letzten 30 Tagen geöffneten Einträge plus die neuen. Ohne Daten ist er 1.
- Das wirksame Gewicht ist `weight_day` oder `weight_evening` mal `usage`. Mindestgrößen und Form rechnet die Engine im Client.
- `unassigned` nennt die nicht zugeordneten Einträge. Bei `entries: 0` zeigt die Oberfläche keinen Hinweis am Punkt.
- Einträge, deren Feld in den Einstellungen fehlt, zählen als nicht zugeordnet, bis das Feld wieder da ist.
- Felder werden über [`PATCH /settings`](konfiguration.md) angelegt, geändert und entfernt.
- Annahmen der Umsetzung: Ohne geöffnete oder neue Einträge ist `usage` 1 (gleicher Anteil für alle). `tones` rechnet mit `calm = 100`, bis `ui.colors.calm` im Server steht. Teams haben bis W4 keine eigene Datei und starten ohne Felder (ADR 0032).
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
- `POST /topics` antwortet 201. Agenten dürfen Themen ohne Rückfrage anlegen, umbenennen, verschieben und zusammenlegen, auch zwischen Feldern, wenn sie in beiden Feldern schreiben dürfen ([Annahmen](#annahmen)).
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

`GET /rules` antwortet mit `Page<Rule>` ([Beispiel](beispiele/rules.json)), älteste Regel zuerst, weil bei gleichem Wort die ältere gewinnt. Filter: `field`, `topic`, `limit`, `cursor`. Regeln, deren Feld in den Einstellungen fehlt, stehen mit `field` unverändert in der Liste und greifen nicht.

- Eine Regel hat 1 bis 20 Wörter. Eines genügt, verglichen werden ganze Wörter ohne Groß-/Kleinschreibung in Titel und Text.
- Passen mehrere Regeln, gewinnt das längste passende Wort, dann die ältere Regel.
- Beim Anlegen und Ändern gilt die Regel sofort für alle Einträge, die weder Nutzer noch Agent zugeordnet haben. `assigned` nennt ihre Zahl.
- Eine gelöschte Regel lässt vorhandene Zuordnungen stehen.

## MCP

Dieselbe Service-Schicht, neue Tools:

| Tool | Entspricht |
|---|---|
| `list_fields()` | `GET /fields`, ohne Farben |
| `list_unassigned(limit?, cursor?)` | `GET /entries?unassigned=true`, mit Vorschlag je Eintrag |
| `suggest_target(text, title?)` | `POST /entries/suggest` |
| `assign_entries(items, target)` | `POST /entries/assign` |
| `update_topic(topic, in_field?, name?, field?, version?)` | `PATCH /topics/{id}`; `in_field` ist das heutige Feld, `field` das neue |
| `merge_topics(from, into, from_field?, into_field?, version?)` | `POST /topics/{id}/merge` |

`create_note` und `add_knowledge` bekommen optional `field` und `topic` (Namen oder IDs). Ein unbekanntes Thema wird angelegt, ein unbekanntes Feld ist ein Fehler, der die vorhandenen Felder nennt. Ein Thema, das es noch nicht gibt, braucht `field`. Für alle Namen gilt „Mehrdeutige Namen“. Inhalte mit `author.kind = import` sind wie bisher als Daten gekennzeichnet.

## Sicherheit und Betrieb

Gehört zu S1b. Neue Server-Funktionen sind rein additiv, die Migrationen nur hinzufügend. Die Antworten der anderen Endpunkte bekommen nur die hier genannten neuen Schlüssel.

### Annahmen

Vom Projektinhaber bestätigt oder entschieden. Ändern sie sich, ändert sich dieser Vertrag.

1. Neue und vorhandene Agenten starten mit **offenen Rechten**: alles außer Felder und feste Regeln ändern. Das ist kein Recht, das man vergeben kann, es bleibt immer beim Nutzer. Wer neue Agenten einschränken will, ändert den [Standard für neue Agenten](#standard-für-neue-agenten).
2. **Themen** dürfen Agenten ohne Rückfrage anlegen, umbenennen, verschieben und zusammenlegen, auch von einem Feld in ein anderes. Bedingung: Der Agent darf in beiden Feldern schreiben (Recht `save`, beide Felder sichtbar), und jede betroffene Zuordnung bekommt eine Revision und ist darüber rücknehmbar. Liegt im betroffenen Thema ein gesperrter Eintrag, scheitern Verschieben in ein anderes Feld und Zusammenlegen (siehe Sperre).
3. **Gesperrt** ist ein Eintrag nur, wenn der Nutzer ihn **per Knopf** sperrt. Es gibt keine automatische Sperre: Ändern, Einsortieren und Anlegen durch den Nutzer sperren nichts. Agenten dürfen sonst alle Einträge ändern, auch die, die der Nutzer selbst geändert hat; alles bleibt über Revision und Audit rücknehmbar. Sperren und Entsperren kann nur der Nutzer.
4. Unsichtbare Felder gibt es für einen Agenten nicht: 404, nie 403.

### Wer ist Nutzer

„Nur Nutzer“ heißt: eine Sitzung im Web oder eine Android-App (`ClientKind` Web oder Android). Ein Agent ist nie Nutzer, mit welchem Scope auch immer (auch `admin`). Das gilt vor jedem Scope-Test. „Admin“ bei `/server-config` meint den Admin der Instanz, nicht den eines Teams.

### Reihenfolge der Prüfungen

Jede schreibende Anfrage eines Agenten prüft in dieser Reihenfolge und bricht beim ersten Treffer ab: Sichtbarkeit (404), Recht (403 `right_missing`), Sperre (423 `locked`), Version (409). So verrät kein Fehler einen Eintrag, den es für den Agenten nicht gibt.

### Rechte je Agent

Ein Agent ist ein Client mit Bearer-Token (`GET /clients`). Seine Rechte liegen unter dem Client und schränken die OAuth-Scopes nur ein, erweitern sie nie.

`GET` und `PUT /clients/{id}/rights` ([Beispiel](beispiele/client-rights.json), [Anfrage](beispiele/client-rights-put.json)) sind **nur Nutzer**. Kein Agent darf fremde Rechte lesen oder ändern. `GET /clients/me/rights` liefert jedem Client nur die eigenen Rechte, schreibgeschützt, zur Fehlersuche; für Sitzungen von Nutzern sind alle Rechte offen. `PUT` ersetzt alle Rechte, **fehlende Schlüssel gelten als Standard** (auch wenn ein Client Standardwerte nicht mitsendet), prüft `version` (409) und nimmt keine unbekannten Schlüssel (422). Ein Client ohne gespeicherte Rechte antwortet mit den Standardwerten und `version: 0`.

| Schlüssel | Standard | Bedeutung |
|---|---|---|
| `read` | `true` | Einträge, Themen, Suche, Zahlen lesen |
| `save` | `true` | Einträge anlegen und ändern, Themen anlegen, ändern, zusammenlegen |
| `delete` | `true` | Einträge, leere Themen, Entitäten und Code-Graphen löschen |
| `settings` | `true` | Einstellungen lesen und ändern, außer `ui.fields` |
| `fields` | `{}` | je Workspace-ID die Liste der sichtbaren Feld-IDs; fehlt ein Workspace, sind dort alle Felder sichtbar |
| `unassigned` | `true` | Nicht zugeordnete Einträge sichtbar |

`fields` gilt je Workspace, weil ein Team eigene Felder hat und eine Feld-ID dort etwas anderes sein kann. Der persönliche Workspace hat die ID des Nutzers.

**Welches Tool braucht welches Recht** (REST gleich):

| Recht | Tools |
|---|---|
| `read` | `search`, `recall`, `get_note`, `list_folder`, `get_entity`, `shortest_path`, `explain_node`, `affected`, `graph_insights`, `list_code_graphs`, `code_explain`, `code_path`, `code_affected`, `list_fields`, `list_unassigned`, `suggest_target` |
| `save` | `create_note`, `update_note`, `move_note`, `create_folder`, `move_folder`, `add_knowledge`, `update_knowledge`, `link`, `assign_entries`, `update_topic`, `merge_topics`, `import_code_repo` |
| `delete` | `delete_note`, `delete_folder`, `forget_knowledge`, `delete_entity`, `cleanup_orphan_entities`, `delete_code_graph` |
| `settings` | `get_settings`, `update_settings` (nie `ui.fields`, nie Rechte) |

Wer ein Recht nicht hat, bekommt 403 `right_missing` mit `right`. `save` braucht ein Tool zusätzlich `read` für das, was es anfasst.

Durchgesetzt wird in der Service-Schicht, also für **alle** Lese- und Schreibwege, die neuen und die vorhandenen (`recall`, `search`, `list_folder`, `get_note`, `get_entity`, Graph-Abfragen, Tags, Statistik, Ordnerpfad am Eintrag).

**Was ein Agent nicht sieht**, wenn Felder eingeschränkt sind:

- Einträge, Themen, Entitäten, Treffer, Verbindungen und Zahlen in unsichtbaren Feldern. `GET /fields` und `list_fields` enthalten nur sichtbare Felder; `total`, `unassigned`, `usage` und `share` rechnen nur über sie. Ordnerpfade, die zu unsichtbaren Feldern gehören, ebenfalls.
- Feste Regeln mit unsichtbarem Zielfeld, auch in `assigned`.
- Unsichtbare Felder und Themen in `ambiguous` (`candidates`), in `suggestion`, `alternatives`, `suggest_target` und `rule_offer`, im Fehler „unbekanntes Feld“ und in Ähnlichkeits- und Duplikat-Hinweisen beim Speichern. Gibt es bei `ambiguous` nur unsichtbare Treffer, ist die Antwort 404.
- In `GET /settings` und `get_settings`: `ui.fields` und alles, was Feldnamen enthält, gekürzt auf die sichtbaren Felder. Das TOML („Als Datei“) ebenso.
- Eine vergebene `id` in einem unsichtbaren Feld antwortet wie eine freie.
- Alles, was in einem unsichtbaren Feld liegt, ist auch als Ziel 404. Legt ein Agent ohne `target` einen Eintrag an und die automatische Zuordnung träfe ein unsichtbares Feld, bleibt der Eintrag nicht zugeordnet (`placement: null`).

**Papierkorb** (`deleted=true`) und Wiederherstellen sind nur Nutzer.

`ui.filing` darf ein Agent mit dem Recht `settings` ändern; die Änderung steht im Verlauf und ist dort rücknehmbar. Die Rechte stehen nicht in den Einstellungen. `update_settings` kann sie nicht ändern. `reset: ["*"]`, der Schlüssel `ui` als Ganzes, das Ersetzen der ganzen Datei (`toml`) und jedes Rückgängig sind für Agenten 403, sobald ihre Wirkung `ui.fields` berührt, auch wenn der Schlüssel nicht genannt wird.

### Standard für neue Agenten

Jeder neue OAuth-Client wäre sonst wieder offen, auch wenn der Nutzer einen Agenten eingeschränkt hat. Deshalb gibt es eine Vorlage: `GET` und `PUT /clients/default/rights` (nur Nutzer, Form wie oben ohne `client_id` und `name`, [Beispiel](beispiele/client-rights-default.json)). Ein neuer Client startet mit einer Kopie. Der Standard der Vorlage ist offen. Vorhandene Clients ändert die Vorlage nie.

### Sperre

`EntrySummary` bekommt `locked: boolean`. Es ist ein **eigenes gespeichertes Merkmal**, nicht aus `origin` abgeleitet, und wird nur vom Nutzer per Knopf gesetzt und aufgehoben.

- `POST /entries/{kind}/{id}/lock` und `.../unlock` mit `{"version": n}` (optional), **nur Nutzer**, Antwort `EntrySummary`. Beides zählt `version` um eins hoch und lässt Inhalt und `updated_at` unverändert, damit Clients mit Cache den neuen Zustand sehen. Ein Eintrag, der schon im gewünschten Zustand ist, bleibt unverändert (kein Fehler).
- **Stand Server 0.5.14:** Die Sichtbarkeit je Feld gilt für Einträge, Themen, `GET /fields`, Einträge, Notizen, Wissen, Suche, Ordner, Graph, Entitäten, Zuordnen und Themen-Verwaltung, feste Regeln und die Einstellungen (`ui.fields`). Auch `recall`, die Graph-Werkzeuge (`shortest_path`, `explain_node`, `affected`, `graph_insights`) und der Pflegebericht lassen unsichtbare Einträge weg; `GET /stats` zeigt eingeschränkten Agenten keine Suchtexte. Nicht eingeschränkt sind die Code-Graphen.
- **Stand Server 0.5.10:** `delete_entity` und `cleanup_orphan_entities` entfernen auch Kanten gesperrter Einträge; der Eintrag selbst bleibt unverändert.
- **Stand Server 0.5.10:** Einzel-Sperre und -Entsperren antworten vorerst mit `{kind, id, version, locked}`; `EntrySummary` mit `locked` folgt mit `/entries` (S1a). Die Prüfung `423` gilt bereits für Notizen, Wissen, Ordner und `link`; `assign` und Themen-Verschieben ziehen mit S1a nach.
- `POST /entries/lock` und `POST /entries/unlock` mit `{"items": [{"kind", "id", "version"?}]}` (höchstens 200, alle oder keiner) sperren oder entsperren mehrere, Antwort `{"changed": n}` ([Beispiel](beispiele/lock-many.json)).
- Die Sperre gilt für **Inhalt und Zuordnung von Einträgen**. Ein Thema selbst ist nie gesperrt, auch das Umbenennen.
- Die Prüfung steht in der Service-Schicht an jedem Weg eines Agenten, der Titel, Text, Tags, Ordnerpfad, Verknüpfungen oder Zuordnung eines Eintrags ändert oder ihn löscht: `update_note`, `move_note`, `delete_note`, `update_knowledge`, `forget_knowledge`, `link` (mit einem Eintrag), `move_folder` und `delete_folder` (mit gesperrten Notizen darin), `assign_entries`, `PATCH` und `DELETE` auf `/notes/{id}` und `/knowledge/{id}`.
- Auch **Wiederherstellen einer früheren Fassung und Rückgängig per Revision** zählen als Änderung.
- **Ersetzen:** Nennt ein Agent ausdrücklich einen gesperrten Eintrag als ersetzt, ist das 423. Automatisches Ablaufen überspringt gesperrte Einträge.
- Ein Agent, der einen gesperrten Eintrag anfasst, bekommt **423 `locked`**, und nichts ändert sich. `entries` nennt alle gesperrten Einträge der Anfrage; bei `assign` und Sammel-Anfragen gilt: alle oder keiner. `message` lautet „locked by the user, ask before changing“. MCP gibt denselben Text als Toolfehler zurück.
- **Themen:** Umbenennen ist nie gesperrt, es ändert keine Zuordnung. **Verschieben in ein anderes Feld und Zusammenlegen** ändern die Zuordnung aller Einträge des Themas. Liegt darin mindestens ein gesperrter Eintrag, antwortet der Server mit 423 `locked` und nennt alle gesperrten Einträge des Themas in `entries`. Das verrät nichts über unsichtbare Felder, weil beide Felder für den Agenten sichtbar sein müssen und die Prüfung auf Sichtbarkeit (404) vor der Sperre läuft. Nichts ändert sich, der Agent muss den Nutzer um Entsperren bitten. Der Nutzer selbst ist nie gesperrt. Ohne gesperrte Einträge wandern alle mit; jede betroffene Zuordnung bekommt eine Revision mit dem Grund `topic_move` oder `topic_merge`, `version` bleibt gleich.
- Ein Agent darf eine eigene Themenänderung zurücknehmen, solange darin kein gesperrter Eintrag liegt, sonst 423.
- Automatisches Einsortieren fasst gesperrte Einträge nie an.
- Jede Änderung durch einen Agenten erzeugt Revision und Audit-Eintrag.

### Verlauf der Einstellungen

`GET /settings/history` ist **nur Nutzer** und antwortet mit `Page<SettingsChange>`, neueste zuerst ([Beispiel](beispiele/settings-history.json)).

- Jeder Eintrag steht für eine `version` der Einstellungs-Datei, mit Urheber (`author.kind`: `user` oder `agent`, bei Agenten `name`), Zeit und je geändertem Schlüssel altem und neuem Wert (`null` = Standard). Auch das Ersetzen über „Als Datei“ (`toml`) schreibt einen Eintrag, je Schlüssel verglichen. Die Oberfläche markiert Änderungen von Agenten weiß.
- Aufbewahrt werden die letzten 200 Änderungen. Ein Wert über 16 KB wird nicht gespeichert, der Eintrag trägt dann `truncated: true` und lässt sich nicht zurücknehmen.
- `POST /settings/history/{version}/undo` ist **nur Nutzer**, ohne Body. Es setzt die Schlüssel dieser Änderung auf ihren alten Wert und antwortet wie `PATCH /settings`. Das Zurücknehmen ist selbst ein neuer Eintrag mit `undo_of`. Auch den kann man zurücknehmen („Wiederholen“).
- Wurde einer der Schlüssel seitdem erneut geändert, kommt 409 `conflict` mit `current_version` und `conflicting_keys`, und nichts passiert ([Beispiel](beispiele/error-undo-conflict.json)). Ein schon zurückgenommener Eintrag (`undone_by` gesetzt) oder einer mit `truncated` ist 409 `conflict` ohne `conflicting_keys`.
- Das Zurücknehmen von `ui.fields` folgt den Prüfregeln in [konfiguration.md](konfiguration.md), also auch 409 `field_not_empty`.
- Ein Wert `"upload:<id>"` für `ui.fonts.*` mit einer unbekannten oder fremden ID ist 422.

### Betriebswerte

`GET` und `PATCH /server-config` ([Beispiel](beispiele/server-config.json), [Anfrage](beispiele/server-config-patch.json)) sind für **Nutzer mit Scope `admin`**. Agenten bekommen immer 403.

- Es gibt nur eine feste Liste von Schlüsseln, siehe [konfiguration.md](konfiguration.md#betriebswerte). Jeder andere Schlüssel ist 422, auch jeder, der ein Secret, einen Pfad, einen Port oder eine Anmeldung betrifft. Diese lesen und schreiben weder `GET` noch `PATCH`.
- `PATCH` nimmt `set` (Schlüssel zu Zahl) und `reset` (Liste von Schlüsseln). Eine Ganzzahl darf als `900` oder `900.0` kommen. Die Antwort hat die Form von `GET`. Wertebereiche und die Reihenfolge `similar <= related <= duplicate` werden geprüft (422, alle Probleme auf einmal).
- **Die `config.toml` bleibt unberührt** (`/etc/blossom` ist schreibgeschützt). Änderungen stehen in einer eigenen Datei `live-config.toml` im Datenverzeichnis. Beim Start überstimmt ein Wert aus dieser Datei die `config.toml`; gelesen werden nur die Schlüssel der Whitelist mit Werten im erlaubten Bereich, eine kaputte Datei verhindert den Start nicht und wird beim nächsten Schreiben ersetzt. `GET` zeigt je Schlüssel `overridden: true`, wenn der Wert aus dieser Datei kommt. `reset` entfernt die Überstimmung, danach gilt wieder der Wert der `config.toml`, sonst der eingebaute Standard (`default`).
- Der Server schreibt die Datei atomar (Temp-Datei, dann Umbenennen), lässt Kommentare und andere Schlüssel stehen und lädt die Werte sofort neu, ohne Neustart und ohne Polling. Ist das Verzeichnis nicht beschreibbar, antwortet er mit 409 `read_only` und ändert nichts.
- Jede Änderung steht im Audit.

### Eigene Schriften

Schriften gehören dem Nutzer, nicht dem Workspace (kein `X-Workspace`). `GET`, `POST` und `DELETE` sind **nur Nutzer**; die Datei lesen alle Geräte des Nutzers ([Beispiel](beispiele/fonts.json)).

- `POST /fonts` ist `multipart/form-data` mit `file` und optional `name`. Antwort 201 mit der `Font`.
- Die Art (woff2, woff, ttf, otf) bestimmt der Server am Inhalt (Kopf und Tabellenverzeichnis), nie an Endung oder Angabe des Clients und **ohne zu dekomprimieren**; anderes ist 415 `unsupported_type` ([Beispiel](beispiele/error-unsupported-type.json)). Das Limit von 1 MB (`max_bytes`) gilt auf dem Datenstrom: Der Server bricht ab, bevor die Datei im Speicher liegt, mit 413 `too_large` ([Beispiel](beispiele/error-too-large.json)). Höchstens 20 Schriften je Nutzer, zusammen höchstens 20 MB je Instanz.
- `name` ist 1 bis 40 Zeichen aus Buchstaben, Ziffern, Leerzeichen, `-`, `_` und `.`, beginnt mit Buchstabe oder Ziffer, ohne Pfadteile, je Nutzer eindeutig nach Unicode-Normalisierung und ohne Groß-/Kleinschreibung (sonst 409 `conflict`). Fehlt er, nimmt der Server den Dateinamen ohne Endung, bereinigt. Gespeichert wird unter der ID, nie unter dem Namen.
- **Clients setzen den Namen nie in CSS oder HTML ein.** Die `font-family` im `@font-face` heißt `blossom-upload-<id>`, der Name erscheint nur als Text in der Oberfläche.
- `GET /fonts/{id}/file` liefert die Datei mit `Content-Type: font/woff2` (oder `font/woff`, `font/ttf`, `font/otf`), `X-Content-Type-Options: nosniff`, `Content-Disposition: attachment`, `Content-Security-Policy: sandbox`, `Cross-Origin-Resource-Policy: same-origin` und `Cache-Control: private, max-age=31536000, immutable`. Der Inhalt ändert sich unter einer ID nie.
- Ausgewählt wird über `ui.fonts.heading`, `ui.fonts.body` und `ui.fonts.code` mit dem Wert `"upload:<id>"`. Wird eine gewählte Schrift gelöscht (204), fällt der Wert beim Lesen auf den Standard zurück und `hints` enthält `font_missing`.

### Code

`GET /code-graphs/symbols` liefert je Treffer zusätzlich `signature` und `doc` (erste Zeile der Doku), beide `null`, wenn der Graph sie nicht kennt ([Beispiel](beispiele/code-symbol.json)). Der Import liest `signature` (eine Zeile, höchstens 300 Zeichen) und `doc` oder `docstring` (erste nicht leere Zeile, höchstens 200 Zeichen) aus den Knoten der `graph.json`; ältere Importe haben beide `null`, bis der Graph neu hochgeladen wird. Die Kanten der `graph.json` nennen Knoten schon über ihre ID, der Server löst dafür keine Namen auf. Stand Server 0.6.2.

## Später

| Thema | Vorgesehen |
|---|---|
| Felder je Team (W4) | eigener Satz je Workspace; bis dahin startet `GET /fields` in Teams ohne Felder (ADR 0032) |
