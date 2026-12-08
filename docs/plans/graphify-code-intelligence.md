# Graphify-inspirierte Code-Verständnis- und Graph-Intelligenz für Blossom

> Stand: 2026-12-08 · Status: Entwurf zur Abstimmung

## Zielbeschreibung

Analyse von [Graphify-Labs/graphify](https://github.com/Graphify-Labs/graphify) und Entwurf, wie sich dessen deterministische Code-Verständnis- und Graph-Analyse-Logik sauber in Blossoms Rust-Architektur (`blossomd`, [Spec §5/§6](../spec.md)) integrieren lässt – **ohne Python-Runtime, ohne zweiten Prozess und ohne LLM-Zwang** (Pi-5-Maßstab: < 50 MB RAM idle, ein Binary).

### Vergleich: Graphify vs. Blossom

| Aspekt | Graphify (`Graphify-Labs/graphify`) | Blossom (Stand `7f54e58`) | Lücke / Chance für Blossom |
|---|---|---|---|
| **Code-Parsing** | Deterministisch lokal per `tree-sitter` (~40 Sprachen): extrahiert Dateien, Klassen/Structs, Funktionen, `defines`, `imports`, `calls`, `inherits`, `uses` mit `L<Zeile>` | Kein Code-AST-Parser ([`blossom-ingest`](../../crates/blossom-ingest/src/lib.rs) ist noch leer; Spec §13 deckt nur Obsidian/MD/PDF/DOCX/Chats ab) | **`tree-sitter` in Rust (`blossom-ingest`)** für ausgewählte Sprachen + Projekt-Import |
| **Markdown-Verständnis** | Extrahiert neben `[[Wikilinks]]` auch Inline-Code-Spans (`` `file.rs::fn()` ``), `# WHY:`/`# NOTE:`-Rationale und ADR-Zitate | Parst `[[Wikilinks]]` + Markdown-Links (`links_to`), Agenten übergeben `entities` manuell | **Erweiterter deterministischer Markdown-Parser** (Code-Spans, Rationale, ADR-Refs) |
| **Kanten-Qualität & Vertrauen** | Jede Kante trägt Konfidenz (`EXTRACTED` / `INFERRED`) und Herkunft; Builtin-Blocklisten verhindern, dass `String`/`Vec`/`Path` zu Hubs werden | `edge` hat `relation`, `weight`, `origin`, aber keine strukturierten Code-Relationen und keine Hub-Unterdrückung | **Kanten-Konfidenz/Evidenz (`source_location`), Builtin-Noise-Filter & Hub-Dämpfung** |
| **Graph-Analyse & MCP** | `query_graph`, `affected` (Blast-Radius), `shortest_path` (Hub-Penalty + Weakest-Link), `god_nodes`, `surprising_connections`, `import_cycles` | `search`, `recall`, `get_entity`, `link`, Louvain-Themencluster ([`graphview.rs`](../../crates/blossom-service/src/graphview.rs)) | **Neue MCP-/Service-Tools** (`affected`, `shortest_path`, `explain_node`, `graph_insights`) |
| **Isolation / Scope** | Ein `graph.json` pro lokalem Projektverzeichnis | Ein zentraler Graph für Jakobs Notizen + Agent-Wissen (`notes`, `knowledge`, `entities`) | **Projekt-Scopes / -Filter**, damit Code-AST-Knoten das persönliche Second Brain im 3D-Graph nicht überfluten |

---

## Spec- und Architektur-Hinweise

- **Spec-Erweiterung (D1 / §8 / §13):** Blossom ist laut [spec.md](../spec.md) primär ein persönliches Second Brain + Agent-Memory (ein Binary, kein Repo-Watcher auf Client-Laptops). Die Aufnahme von Code-AST-Analyse (neue Knoten-/Kantentypen, Projekt-Scopes und `tree-sitter` in `blossom-ingest`) erweitert Spec §7, §8, §9, §10 und §13 und erhält bei Umsetzung ein eigenes ADR unter `docs/adr/`.

---

## Offene Design-Entscheidungen

1. **Anwendungsfall (Code-Quellen):** Wie soll Code in Blossom landen?
   - **Option A (Empfohlen):** Fokus auf **Graph-Intelligenz + Repo-Import** – Projekte werden per Upload (ZIP/Tar oder kleiner CLI-Push) in einen eigenen Projekt-Ordner/-Scope importiert, und Blossom baut daraus einen abfragbaren Code- & Doku-Graph.
   - **Option B:** Nur **Graph-Intelligenz für Notizen/Wissen** (kein Code-AST-Parser, nur smartes Markdown-Symbol-Linking + `affected`/`shortest_path`/`god_nodes`/Hub-Schutz auf den bestehenden Daten).
2. **Trennung im 3D-Graph:** Wenn ein Codebase-Import 1.000–3.000 Symbol-Knoten erzeugt, sollen Code-Knoten standardmäßig im Haupt-Graph ausgeblendet bleiben (nur über Projekt-/Scope-Umschalter oder für MCP-Queries sichtbar), damit persönliche Notizen sauber bleiben?
3. **Sprachumfang v1:** Welche Sprachen soll `blossom-ingest` in Phase 1 per `tree-sitter` abdecken? (Vorschlag: **Rust, TypeScript/JavaScript, Python, Bash, SQL, Markdown** – hält Binary-Zuwachs moderat bei ~2–4 MB.)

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

### Phase 1: Graph-Intelligenz & Kanten-Qualität (ohne AST, sofort wirksam)

Erweitert Blossoms bestehendes Datenmodell und die Service-/MCP-Schicht um Graphifys Graph-Traversal- und Analyse-Konzepte.

- **`blossom-domain` ([`entity.rs`](../../crates/blossom-domain/src/entity.rs)) & Migration in `blossom-store`:**
  - Kanten-Metadaten auf `Edge`:
    - `confidence`: `extracted` | `inferred` | `semantic` (analog Graphifys `EXTRACTED` / `INFERRED`, rückwärtskompatibel per DB-Migration: Default `extracted` bzw. `semantic` für `similar`).
    - `evidence`: optionales Text-/JSON-Feld (`source_location`, z. B. `"L42"`, oder Herleitungshinweis).
  - Strukturierte Relationen: `references`, `defines`, `imports`, `calls`, `implements`.
- **`blossom-service` (`graph_analysis.rs`):**
  - `affected(actor, seed, relations?, max_depth)`: Blast-Radius über strukturelle Kanten mit Hub-Dämpfung (unterdrückt Mega-Hubs oberhalb einer Grad-Schwelle/Perzentilgrenze; liefert Pfad + `via_relation` + `via_location`).
  - `shortest_path(actor, src, dst)`: Kürzester Pfad zwischen zwei Knoten mit **Hub-Penalty** (Kanten über Knoten mit hohem Grad kosten mehr) und **Weakest-Link-Konfidenz** (`extracted > inferred > semantic`).
  - `explain_node(actor, id_or_name)`: Strukturierte Zusammenfassung eines Knotens (Herkunft, Themen-Cluster, gruppierte ein-/ausgehende Kanten nach Relation und Konfidenz).
  - `graph_insights(actor, scope?)`: `god_nodes` (zentralste echte Konzepte unter Ausschluss von Datei-Hubs/Builtin-Noise) und `surprising_connections` (Cross-Cluster-Brücken).
- **`blossom-mcp` ([`tools.rs`](../../crates/blossom-mcp/src/tools.rs), [`params.rs`](../../crates/blossom-mcp/src/params.rs)):**
  - Neue MCP-Tools: `affected(target, depth?)`, `shortest_path(source, target)`, `explain_node(target)`, `graph_insights(scope?)`.

---

### Phase 2: Deterministische Code- & Doku-Extraktion (`blossom-ingest`)

Implementiert den Code-AST-Parser direkt in Rust – kein LLM, keine Python-Abhängigkeit.

- **`blossom-ingest` ([`Cargo.toml`](../../crates/blossom-ingest/Cargo.toml), [`lib.rs`](../../crates/blossom-ingest/src/lib.rs)):**
  - Einbindung von `tree-sitter` und ausgewählten Sprach-Grammatiken (`tree-sitter-rust`, `tree-sitter-typescript`, `tree-sitter-python`, `tree-sitter-bash`) hinter einem `CodeExtractor`-Trait (optional per Cargo-Feature `code-ast`).
  - **Pipeline (`extract_repository`):**
    1. **Dateiscanner:** respektiert `.gitignore`, überspringt Binärdateien/Lockfiles, berechnet SHA-256 `content_hash` für inkrementelle Updates.
    2. **AST-Pass:** Datei- und Symbol-Knoten (Structs/Classes/Traits/Interfaces/Functions/Methods) mit `source_file` + `source_location` (`L<start>-L<end>`), `defines`/`calls`/`implements`/`imports`-Kanten als `extracted`. Sprach-spezifische Builtin-Blocklisten (z. B. Rust `String`/`Option`/`Vec`/`Result`, außer lokal überschattet).
    3. **Cross-File Symbol Resolution:** Löst `imports` / `calls` / `references` über Dateipfade und eindeutige Exporte als `inferred`-Kanten auf.
    4. **Erweiterter Markdown-Extraktor:** Erkennt zusätzlich zu `[[Wikilinks]]` auch Inline-Code-Referenzen auf Dateien/Symbole (`` `crates/blossom-service/src/graph.rs` ``, `` `Service::recall` ``) und `# WHY:` / `# NOTE:`-Rationale-Hinweise.

---

### Phase 3: Projekt-Scopes, Import-API & UI-Integration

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
