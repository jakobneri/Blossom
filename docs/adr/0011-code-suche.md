# 0011: Symbolsuche und Fokus für Code-Graphen

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Code-Graphen (ADR 0010) waren bisher nur über den einzelnen `code`-Knoten im Hauptgraph erreichbar und nicht durchsuchbar. Bei großen Repositories mit bis zu 30.000 Symbol-Knoten zeigt `/code/{id}` zudem nur die 5.000 Knoten mit dem höchsten Grad (`truncated = true`), sodass schwach vernetzte Symbole gar nicht geladen sind.

Gleichzeitig sollen die Hauptsuche (`/search`), `recall` und die MCP-Tools für Notizen und Agent-Wissen unverändert bleiben: Code-Symbole dürfen nicht in `chunk_fts` landen und keine Embeddings bekommen.

## Entscheidung

1. **Eigener Endpunkt mit `LIKE`-Suche:** `GET /api/v1/code-graphs/symbols?q=…&graph=…&limit=…` (Scope `notes:read`, `q` getrimmt 2–100 Zeichen, `limit` Standard 20 / max. 50) durchsucht `code_node.label` und zusätzlich `code_node.source_file` case-insensitive per `LIKE … ESCAPE '\'` (mit escapten `%`, `_` und `\`) in nicht gelöschten Graphen des Owners. Ranking: exakter Treffer auf `label`, Präfix, Teilstring, dann Treffer nur in `source_file`; innerhalb jeder Stufe nach Grad absteigend, dann nach `label`.
2. **Vorberechneter Grad in `code_node`:** `code_node` erhält die Spalte `degree` (Migration `0008`), die beim Import/Re-Import aus `code_edge` berechnet wird. Dadurch vermeidet die Symbolsuche teure korrelierte Unterabfragen über `code_edge` bei breiten Suchbegriffen auf großen Graphen.
3. **Fokus im Teilgraph:** `GET /api/v1/code-graphs/{id}/graph` erhält den optionalen Parameter `focus=<key>`. Ist der Graph durch `limit` gekürzt, bleiben der Fokus-Knoten und seine direkten Nachbarn trotzdem enthalten (dafür fallen Knoten mit dem niedrigsten Grad heraus; das `limit` gilt weiter). Ein unbekannter `focus`-Key liefert `404`.
4. **Trennung in der Webapp:** Die Hauptsuche (`GET /api/v1/search`), `recall` und alle MCP-Tools bleiben unverändert. Nur die Webapp fragt `/code-graphs/symbols` zusätzlich ab und zeigt Code-Treffer unter den regulären Treffern in einer eigenen Gruppe „Code“.

## Konsequenzen

- Code-Symbole sind in der Webapp (Seitenleiste, Code-Übersicht `/code`, Suchleiste im Code-Graph) direkt auffindbar und per Deep-Link (`/code/{id}?symbol=<key>`) ansteuerbar, ohne Notizsuche, `recall` oder Embeddings aufzublähen.
- Vorhandene Code-Graphen, die vor Migration `0008` importiert wurden, starten mit `degree = 0` und erhalten ihre exakten Grade beim nächsten Re-Import.
- Spec §10 und §14 werden ergänzt.
