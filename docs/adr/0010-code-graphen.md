# 0010: Code-Graphen als eigene Graphen hinter einer Node

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Der Projektinhaber will Code-Verständnis à la [Graphify](https://github.com/Graphify-Labs/graphify) in Blossom (Plan `docs/plans/graphify-code-intelligence.md`, Phase 2/3). Ein Repo erzeugt Tausende Symbol-Knoten. Im Hauptgraph würden sie Notizen, Themen-Wolken, Suche und Embeddings überfluten. Graphify selbst parst Code deterministisch mit tree-sitter für ~40 Sprachen, mit je Sprache eigenen Resolvern. Das in Rust nachzubauen würde das Binary um viele MB vergrößern und wäre über Jahre Pflegeaufwand.

## Entscheidung

1. **Ein Repo ist genau eine Node im Hauptgraph.** Neue Knotenart `code` (Form: Dodekaeder). Sie hängt per Kante `about` an der Projekt-Entität (z. B. „Blossom“), wenn beim Import eine angegeben ist. Ihre Symbole erscheinen nie im Hauptgraph, nicht in `/search`, `recall` oder den Themen-Clustern, und sie bekommen keine Embeddings.
2. **Antippen öffnet den Code-Graph als eigene Ansicht** (`/code/{id}` in der Webapp, damit auch in der Android-WebView). Gleiche Nebula-Darstellung. Die Themen-Wolken sind dort Graphifys Communities, und Formen zeigen den Symboltyp (Datei, Klasse/Struct, Funktion, Doku).
3. **Blossom parst keinen Code.** Graphify läuft lokal auf dem Rechner mit dem Repo (`GRAPHIFY_BACKEND=none graphify .`, nur AST, kein LLM). Dessen `graphify-out/graph.json` (node-link-Format, `schema_version` 1) wird hochgeladen: `POST /api/v1/code-graphs`, dazu ein kleines Skript `deploy/code/push-graph.sh`. Kein tree-sitter, keine neue schwere Abhängigkeit in `blossomd`.
4. **Eigener Speicher-Namespace:** Tabellen `code_graph`, `code_node`, `code_edge`, alle mit `owner_id`. Ein erneuter Import ersetzt den Graph eines Repos in einer Transaktion (Snapshot statt Diff). Pro Import gibt es eine `revision` an `code_graph` und einen `audit`-Eintrag, nicht pro Symbol. Löschen ist Soft-Delete von `code_graph`.
5. **Agenten** fragen Code-Graphen über eigene MCP-Tools ab (`list_code_graphs`, `code_explain`, `code_path`, `code_affected`). Diese nutzen die Algorithmen aus `graph_analysis.rs` (ADR 0009) über eine gemeinsame Adjazenz-Abstraktion. Symbolnamen stammen aus fremdem Code und werden wie `source=import` als Daten markiert.
6. **Grenzen** (Pi-5-Maßstab): Upload höchstens 16 MB, höchstens 30.000 Knoten und 100.000 Kanten je Repo, die Ansicht zeigt höchstens 5.000 Knoten (nach Grad, `truncated` gesetzt). Gerechnet wird nur auf Anfrage, ohne Cache und ohne Hintergrundjob.

## Konsequenzen

- Der Hauptgraph bleibt übersichtlich, Code ist trotzdem verknüpft und auffindbar.
- Code-Verständnis ist so gut wie Graphify und wächst ohne Arbeit in Blossom mit. Dafür braucht der Rechner mit dem Repo Graphify (Python) und einen manuellen oder per Git-Hook ausgelösten Upload.
- Kein Live-Abgleich: Ein Code-Graph zeigt den Stand des letzten Uploads (`built_at_commit` wird angezeigt).
- Spec §7 (Datenmodell), §8 (Graph), §9 (MCP), §10 (REST), §13 (Import) und §14 (Webapp) werden ergänzt. Plan-Phase 2/3 sind in dieser Form ersetzt.
