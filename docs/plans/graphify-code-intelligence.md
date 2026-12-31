# Graphify-inspirierte Code-Verständnis- und Graph-Intelligenz für Blossom

> Stand: 2026-12-08 · Status: **Option B in Phase 1 umgesetzt ([ADR 0009](../adr/0009-graph-werkzeuge.md)); Phasen 2 & 3 ersetzt durch [ADR 0010](../adr/0010-code-graphen.md)**

## Zielbeschreibung

Analyse von [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) und Entwurf, wie sich dessen deterministische Code-Verständnis- und Graph-Analyse-Logik sauber in Blossoms Rust-Architektur (`blossomd`, [Spec §5/§6](../spec.md)) integrieren lässt – **ohne Python-Runtime, ohne zweiten Prozess und ohne LLM-Zwang** (Pi-5-Maßstab: < 50 MB RAM idle, ein Binary).

### Vergleich: Graphify vs. Blossom

| Aspekt | Graphify (`Graphify-Labs/graphify`) | Blossom (Stand `7f54e58`) | Lücke / Chance für Blossom |
|---|---|---|---|
| **Code-Parsing** | Deterministisch lokal per `tree-sitter` (~40 Sprachen): extrahiert Dateien, Klassen/Structs, Funktionen, `defines`, `imports`, `calls`, `inherits`, `uses` mit `L<Zeile>` | Kein Code-AST-Parser ([`blossom-ingest`](../../crates/blossom-ingest/src/lib.rs) ist noch leer; Spec §13 deckt nur Obsidian/MD/PDF/DOCX/Chats ab) | **`tree-sitter` in Rust (`blossom-ingest`)** für ausgewählte Sprachen + Projekt-Import |
| **Markdown-Verständnis** | Extrahiert neben `[[Wikilinks]]` auch Inline-Code-Spans (`` `file.rs::fn()` ``), `# WHY:`/`# NOTE:`-Rationale und ADR-Zitate | Parst `[[Wikilinks]]` + Markdown-Links (`links_to`), Agenten übergeben `entities` manuell | **Erweiterter deterministischer Markdown-Parser** (Code-Spans, Rationale, ADR-Refs) |
| **Kanten-Qualität & Vertrauen** | Jede Kante trägt Konfidenz (`EXTRACTED` / `INFERRED`) und Herkunft; Builtin-Blocklisten verhindern, dass `String`/`Vec`/`Path` zu Hubs werden | `edge` hat `relation`, `weight`, `origin`, aber keine strukturierten Code-Relationen und keine Hub-Unterdrückung | **Kanten-Konfidenz/Evidenz (`source_location`), Builtin-Noise-Filter & Hub-Dämpfung** |
| **Graph-Analyse & MCP** | `query_graph`, `affected` (Blast-Radius), `shortest_path` (Hub-Penalty + Weakest-Link), `god_nodes`, `surprising_connections`, `import_cycles` | `search`, `recall`, `get_entity`, `link`, Louvain-Themencluster ([`graphview.rs`](../../crates/blossom-service/src/graphview.rs)) | **Neue MCP-/Service-Tools** (`affected`, `shortest_path`, `explain_node`, `graph_insights`) |
| **Isolation / Scope** | Ein `graph.json` pro lokalem Projektverzeichnis | Ein zentraler Graph für des Projektinhabers Notizen + Agent-Wissen (`notes`, `knowledge`, `entities`) | **Projekt-Scopes / -Filter**, damit Code-AST-Knoten das persönliche Second Brain im 3D-Graph nicht überfluten |

---

## Spec- und Architektur-Hinweise

- **Spec-Erweiterung (D1 / §8 / §13):** Blossom ist laut [spec.md](../spec.md) primär ein persönliches Second Brain + Agent-Memory (ein Binary, kein Repo-Watcher auf Client-Laptops). Die Aufnahme von Code-AST-Analyse (neue Knoten-/Kantentypen, Projekt-Scopes und `tree-sitter` in `blossom-ingest`) erweitert Spec §7, §8, §9, §10 und §13 und erhält bei Umsetzung ein eigenes ADR unter `docs/adr/`.

---

## Design-Entscheidung (2026-12-08)

- **Gewählt: Option B (reine Graph-Intelligenz auf dem bestehenden Datenmodell, [ADR 0009](../adr/0009-graph-werkzeuge.md)).**
  - Phase 1 wurde ohne Code-Parser (`tree-sitter`), ohne Repo-Import, ohne neue DB-Spalten/Migrationen und ohne neue Graph-Abhängigkeiten umgesetzt.
  - Die Kanten-Konfidenz (`stated` > `extracted` > `semantic`) wird rein aus `relation` und `origin` abgeleitet statt als zusätzliche DB-Spalte gespeichert.
  - `blossom-service` (`graph_analysis.rs`) und `blossom-mcp` stellen `shortest_path`, `explain_node`, `affected` und `graph_insights` bereit.
- **Ersetzt durch [ADR 0010](../adr/0010-code-graphen.md):** Die ursprünglichen **Phasen 2 und 3** (`tree-sitter`-AST-Parsing in `blossom-ingest`, Projekt-Scopes im Hauptgraph, ZIP-Code-Import) werden nicht in `blossomd` nachgebaut. Stattdessen läuft Graphify lokal auf dem Rechner mit dem Repo (`GRAPHIFY_BACKEND=none graphify .`) und lädt `graphify-out/graph.json` über `POST /api/v1/code-graphs` in einen eigenen Speicher-Namespace (`code_graph`, `code_node`, `code_edge`) hinter einer `code`-Node hoch.

### Ursprüngliche Entscheidungsoptionen

1. **Anwendungsfall (Code-Quellen):** Wie soll Code in Blossom landen?
   - **Option A:** Fokus auf **Graph-Intelligenz + Repo-Import** – Projekte werden per Upload (ZIP/Tar oder kleiner CLI-Push) in einen eigenen Projekt-Ordner/-Scope importiert, und Blossom baut daraus einen abfragbaren Code- & Doku-Graph. *(zurückgestellt)*
   - **Option B (Gewählt):** Nur **Graph-Intelligenz für Notizen/Wissen** (kein Code-AST-Parser, `affected`/`shortest_path`/`explain_node`/`graph_insights`/Hub-Schutz auf den bestehenden Daten).
2. **Trennung im 3D-Graph:** Entfällt vorerst mit dem Zurückstellen von Phase 2/3.
3. **Sprachumfang v1:** Entfällt vorerst mit dem Zurückstellen von Phase 2.

---

## Vorgeschlagene Architektur

Die Umsetzung ist in drei sauber getrennte Ausbaustufen gegliedert, die jeweils einzeln testbar und deploybar sind.

```mermaid
flowchart LR
    Repo["Repo-Upload / ZIP / CLI-Push"] --> Ingest["blossom-ingest (tree-sitter + MD-Parser)"]
    Notes["Notizen & Markdown"] --> Ingest
    Ingest -->|"Knoten + EXTRACTED/INFERRED Kanten"| Service["blossom-service (Graph-Analyse & Query)"]
    Service --> Store["blossom-store (SQLite + FTS5 + sqlite-vec)"]
    Service --> MCP["blossom-mcp (affected, path, explain, hubs)"]
    Service --> API["blossom-api & 3D-Graph (Projekt-Filter, Insights)"]
```

---

### Phase 1: Graph-Intelligenz & Kanten-Qualität (umgesetzt per Option B, ohne Schema-Änderung)

Erweitert Blossoms bestehende Service- und MCP-Schicht um Graphifys Graph-Traversal- und Analyse-Konzepte auf dem vorhandenen Datenmodell (siehe [ADR 0009](../adr/0009-graph-werkzeuge.md)):

- **Abgeleitete Konfidenz (ohne DB-Migration):** `similar` → `semantic`, `links_to`/`tagged` oder `origin == system` → `extracted`, `mentions`/`relation:*` von `agent`/`user`/`llm` → `stated`.
- **`blossom-service` (`graph_analysis.rs`):**
  - `affected(actor, seed, max_depth)`: Geschichtete Nachbarschaft über `links_to`, `mentions`, `relation:*` (ohne `similar`/`tagged`) mit Hub-Dämpfung (Knoten oberhalb von 6 expliziten Kanten werden gelistet, aber nicht weiter expandiert).
  - `shortest_path(actor, src, dst, max_depth)`: Dijkstra mit **Hub-Penalty** (Zwischenknoten mit Grad > 2 kosten mehr) und **Weakest-Link-Konfidenz** (`stated > extracted > semantic`).
  - `explain_node(actor, id_or_name)`: Kompakte Knoten-Zusammenfassung (Art, Titel, Themen-Cluster, Grad, nach Relation und Konfidenz gruppierte Kanten).
  - `graph_insights(actor)`: Zentrale Knoten (ohne Besitzer-Entität und `Tag`-Knoten) und Cross-Topic-Brücken zwischen Louvain-Clustern.
- **`blossom-mcp` ([`tools.rs`](../../crates/blossom-mcp/src/tools.rs), [`params.rs`](../../crates/blossom-mcp/src/params.rs)):**
  - Neue Read-Only-MCP-Tools: `affected`, `shortest_path`, `explain_node`, `graph_insights`.

---

### Phase 2: Deterministische Code- & Doku-Extraktion (`blossom-ingest`) *(ersetzt durch [ADR 0010](../adr/0010-code-graphen.md))*

Implementiert den Code-AST-Parser direkt in Rust – kein LLM, keine Python-Abhängigkeit.

- **`blossom-ingest` ([`Cargo.toml`](../../crates/blossom-ingest/Cargo.toml), [`lib.rs`](../../crates/blossom-ingest/src/lib.rs)):**
  - Einbindung von `tree-sitter` und ausgewählten Sprach-Grammatiken (`tree-sitter-rust`, `tree-sitter-typescript`, `tree-sitter-python`, `tree-sitter-bash`) hinter einem `CodeExtractor`-Trait (optional per Cargo-Feature `code-ast`).
  - **Pipeline (`extract_repository`):**
    1. **Dateiscanner:** respektiert `.gitignore`, überspringt Binärdateien/Lockfiles, berechnet SHA-256 `content_hash` für inkrementelle Updates.
    2. **AST-Pass:** Datei- und Symbol-Knoten (Structs/Classes/Traits/Interfaces/Functions/Methods) mit `source_file` + `source_location` (`L<start>-L<end>`), `defines`/`calls`/`implements`/`imports`-Kanten als `extracted`. Sprach-spezifische Builtin-Blocklisten (z. B. Rust `String`/`Option`/`Vec`/`Result`, außer lokal überschattet).
    3. **Cross-File Symbol Resolution:** Löst `imports` / `calls` / `references` über Dateipfade und eindeutige Exporte als `inferred`-Kanten auf.
    4. **Erweiterter Markdown-Extraktor:** Erkennt zusätzlich zu `[[Wikilinks]]` auch Inline-Code-Referenzen auf Dateien/Symbole (`` `crates/blossom-service/src/graph.rs` ``, `` `Service::recall` ``) und `# WHY:` / `# NOTE:`-Rationale-Hinweise.

---

### Phase 3: Projekt-Scopes, Import-API & UI-Integration *(ersetzt durch [ADR 0010](../adr/0010-code-graphen.md))*

- **`blossom-store` / `blossom-service`:**
  - Optionaler `project`/`scope` bzw. virtueller Wurzelordner (`Code/<projekt>/...`).
  - Repo-Ingest über `POST /api/v1/import` (ZIP-Archiv) oder `POST /api/v1/projects/ingest` inkl. inkrementellem Re-Ingest via `content_hash`.
  - Embeddings für reine Code-Symbole optional überspringbar (spart RAM und Embedding-Zeit auf dem Pi 5).
- **`web/` (optional):**
  - Projekt-/Scope-Umschalter im Graph/Ordnerbaum und Anzeige von `confidence` + `source_location` in der Node-Detailkarte.

---

## Verifikationsplan

### Automatisierte Tests
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd web && npm run lint && npm run build
```
- `blossom-ingest`: Deterministische AST-Extraktion auf Rust-, TypeScript-, Python- und Markdown-Fixtures (inkl. Builtin-Filter, Cross-File-Resolution).
- `blossom-service`: Tests für `affected`, `shortest_path` (Hub-Penalty), `explain_node`, `graph_insights` und inkrementellen Re-Ingest via `content_hash`.
- `blossom-mcp`: End-to-End-Tool-Tests für die neuen MCP-Tools.

### Manuelle Prüfung
1. Blossom-eigenes Repo als Test-Projekt in einen separaten Scope importieren; RAM (`/health`) und Import-Dauer auf dem Pi 5 messen.
2. Über Claude Code / Gemini CLI per MCP `explain_node("Service")`, `shortest_path(...)` und `affected(...)` abfragen.
3. Im Browser prüfen, dass der Standard-3D-Graph der persönlichen Notizen unverändert schnell (< 200 ms) und übersichtlich bleibt.
