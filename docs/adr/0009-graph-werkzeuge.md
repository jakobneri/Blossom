# 0009: Graph-Analyse-Werkzeuge für MCP ohne Code-Parser (Option B)

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Agenten konnten den Wissensgraph bisher nur über `get_entity` (direkte Nachbarn einer Entität) und die Webapp über `/graph` bzw. `/neighbors` abfragen. Für mehrstufige Zusammenhänge fehlten deterministische Analyse-Werkzeuge: kürzeste Pfade zwischen Konzepten unter Vermeidung von Mega-Hubs, eine kompakt gruppierte Knoten-Erklärung, ein schrittweiser Auswirkungsradius (`affected`) sowie ein Überblick über zentrale Themenknoten und Brücken zwischen Themen-Clustern.

Der Entwurf [graphify-code-intelligence.md](../plans/graphify-code-intelligence.md) stellte dafür Option A (inkl. `tree-sitter`-Code-AST-Parser, Projekt-Scopes und neuen DB-Spalten) und Option B (reine Graph-Intelligenz auf dem bestehenden Datenmodell) gegenüber. Ein Code-Parser samt Grammatiken würde Binary-Größe, Komplexität und Scope über Blossoms Fokus als persönliches Second Brain hinaus erweitern.

## Entscheidung

- **Option B umgesetzt (Phase 1 ohne AST und ohne Schema-Änderung):** Kein `tree-sitter`, kein Repo-Import, keine neuen DB-Spalten und keine neuen Graph-Abhängigkeiten. Phasen 2 und 3 des Entwurfs bleiben zurückgestellt.
- **Abgeleitete Kanten-Konfidenz:** Die Konfidenz wird pro Abfrage rein aus `relation` und `origin` bestimmt:
  - `similar` → `semantic`
  - `links_to`, `tagged` oder `origin == system` (sofern nicht `similar`) → `extracted`
  - `mentions` oder `relation:*` von `agent`, `user` (oder `llm`) → `stated`
- **Vier Analyse-Methoden in `blossom-service` (`graph_analysis.rs`):** Alle berechnen ihr Ergebnis zustandslos pro Aufruf im Speicher über das bestehende Graph-Laden und Louvain-Clustering (`graphview.rs`), ohne Cache und ohne Hintergrund-Job, unter strikter Prüfung von `owner_id` und Read-Scopes:
  1. `shortest_path(src, dst, max_depth?)`: Dijkstra mit Hub-Penalty (Zwischenknoten mit Grad > 2 erhöhen die Schrittkosten) und schwächster Konfidenz entlang des Pfads (`stated > extracted > semantic`).
  2. `explain_node(id_or_name)`: Kompakte, begrenzte Zusammenfassung mit Art, Label, Louvain-Themencluster, Grad und Kanten gruppiert nach `relation` und `confidence`.
  3. `affected(seed, max_depth?)`: Geschichtete Nachbarschaft über strukturelle Kanten (`links_to`, `mentions`, `relation:*`; ohne `similar` und `tagged`) mit Hub-Dämpfung (Knoten oberhalb von 6 expliziten Kanten werden in ihrer Schicht gelistet, aber nicht weiter expandiert).
  4. `graph_insights()`: Zentrale Knoten nach explizitem/nicht-Tag-Grad (ohne die Besitzer-Entität und ohne `Tag`-Knoten) sowie Cross-Topic-Brücken zwischen verschiedenen Louvain-Clustern.
- **Vier Read-Only-MCP-Tools (`read_only_hint = true`):** `shortest_path`, `explain_node`, `affected` und `graph_insights` lösen Knoten wahlweise per UUID, Entitätsname/-alias, Notizpfad/-titel oder Wissensanfang auf und behalten bei Notizen das `source`-Feld samt `import`-Markierung (`mark_imports`) bei.

## Konsequenzen

- Das Effizienz-Budget auf dem Pi 5 (RAM idle < 50 MB, ein Binary, keine Polling-Loops) bleibt unverändert; alle Berechnungen laufen in Millisekunden auf dem geladenen Teilgraph.
- Bestehende Datenbanken brauchen keine Migration; die Logik liegt vollständig in `blossom-service` und lässt sich später bei Bedarf auch über REST bereitstellen.
- Spec §8 und §9 sowie [graphify-code-intelligence.md](../plans/graphify-code-intelligence.md) angepasst.
