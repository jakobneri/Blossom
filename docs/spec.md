# Blossom – Spec v1.0

Stand: 2026-12-07 · Status: final abgestimmt mit dem Projektinhaber · v1.1: self-hosted statt Pi-only (ADR 0002) · v1.2: M4.5 Statistik + Embedding-Funktionen (ADR 0005) · v1.3: Einstellungs-Datei für Darstellung und Verhalten (ADR 0012) · v1.4: Gültigkeit, Ablösung und verwandte Fakten (ADR 0013) · v1.5: neue Oberfläche mit Feldern und Themen (ADR 0026)

## 1. Vision

Blossom ist ein persönliches, self-hosted AI-Gedächtnis. Es läuft auf beliebiger eigener Linux-Hardware; Referenz und Effizienz-Maßstab ist ein Raspberry Pi 5. Es hat zwei gleichrangige Nutzer: der Projektinhaber und seine LLM-Agenten (Claude, Gemini). Agenten lesen und schreiben von überall über MCP. Der Projektinhaber sieht und bearbeitet alles in einer Webapp (Ordner, Editor, 3D-Graph), einer Android-App und einer macOS-App. Der Server braucht kein LLM: Struktur kommt von den Agenten, Suche und Ähnlichkeit von lokalen Embeddings.

## 2. Leitentscheidungen

| # | Entscheidung |
|---|---|
| D1 | Zweck: Second Brain für den Projektinhaber **und** Memory-Layer für Agenten |
| D2 | API-first: REST-API und MCP-Server sind der Kern, alle Clients nutzen dieselbe Service-Schicht |
| D3 | Backend in Rust, **ein Binary** `blossomd` (API, MCP, Worker, Web-Assets) |
| D4 | Hosting: self-hosted auf beliebigem Linux-Rechner (x86_64 oder aarch64). Referenz: Raspberry Pi 5, 8 GB RAM, 256 GB M.2 SSD. Öffentlich via Cloudflare Tunnel (Referenz) oder eigenem Reverse-Proxy mit TLS |
| D5 | Effizienz ist Kernziel: wenig RAM, wenig Strom, flüssig |
| D6 | Storage: SQLite (WAL) + `sqlite-vec` + FTS5, hinter einem `VectorStore`-Trait |
| D7 | Kein LLM im Server nötig. Optionales LLM-Modul, standardmäßig aus, kostenoptimiert |
| D8 | Zwei Bereiche: **Notizen/Doku** (der Projektinhaber liest) und **Agent-Wissen** (nur für Agenten, im Graph sichtbar und korrigierbar). In der neuen Oberfläche heißt beides **Eintrag** und sieht gleich aus (ADR 0026) |
| D9 | Ordneransicht (virtuell in DB) + 3D-Graph, Markdown-Export. Wird mit dem Umstieg auf die neue Oberfläche durch Felder und Themen ersetzt, der Pfad bleibt für den Export (ADR 0026) |
| D10 | Login: Google OAuth als Identität; Blossom ist eigener OAuth 2.1 Server für Agenten |
| D11 | Datenquellen: eigene Notizen + externe Quellen (Import) |
| D12 | Web: TypeScript + React + three.js, statisch gebaut, Node nur zur Build-Zeit |
| D13 | Android und macOS: online-first, nur Offline-Warteschlange für neue Notizen (ADR 0016) |
| D14 | Keine Disk-Verschlüsselung auf dem Server vorausgesetzt; verschlüsselte Backups; Datenmodell multi-user-fähig |
| D15 | Backup: restic → Synology-NAS (spiegelt auf externes NAS), optional rclone → Google Drive |
| D16 | Lizenz: FSL-1.1-MIT (Functional Source License), Copyright siehe `LICENSE.md`. Quelloffen lesbar, Self-Hosting und eigene Anpassung frei; konkurrierende Produkte und Hosting-Dienste ausgeschlossen; jede Version wird nach 2 Jahren MIT (ADR 0023). Ersetzt „vorerst keine Lizenz, später MIT“ |

## 3. Nicht-Ziele (v1)

- Desktop-App, iOS-App.
- Multi-User im Betrieb (nur vorbereitet).
- Chat-UI in Blossom: Gespräche mit dem Gedächtnis laufen in Claude/Gemini.
- Live-Sync mit Fremdsystemen (Mail, Kalender); nur Import.
- Volle Ende-zu-Ende-Verschlüsselung.

## 4. Nutzungsszenarien

1. **Agent schreibt:** In Claude sagt der Projektinhaber „merk dir, dass …“ oder „leg eine Notiz zu X an“. Claude ruft `add_knowledge` bzw. `create_note` mit Pfad, Tags, Entitäten und Links auf.
2. **Agent liest:** Claude/Gemini ruft `search` oder `get_entity` auf, bevor es antwortet.
3. **Quick-Capture:** Der Projektinhaber tippt am Handy eine Notiz, auch offline. Sie landet in `Inbox/`.
4. **Aufräumen:** „Räum meine Inbox auf“ → Agent holt `list_folder("Inbox/")`, setzt Pfad, Tags, Entitäten per `update_note`.
5. **Erkunden:** In der Webapp navigiert der Projektinhaber den 3D-Graph, klickt Nodes, bearbeitet Notizen, korrigiert Agent-Wissen.
6. **Import:** Obsidian-Vault, Dokumente oder Chat-Exports hochladen → Notizen oder Agent-Wissen.

## 5. Architektur

```
  Claude (Web/Desktop/Mobile/Code)   Gemini CLI       Browser (Webapp)     Android-App
            │ MCP (Streamable HTTP + OAuth)  │              │ HTTPS             │ HTTPS
            └───────────────┬───────────────┘              │                    │
                            ▼                               ▼                    ▼
                    Cloudflare Edge ──── Cloudflare Tunnel (cloudflared auf dem Host)
                                                │ http://127.0.0.1:8081
                                                ▼
 ┌──────────────────────────── blossomd (ein Rust-Prozess, tokio) ─────────────────────────────┐
 │  axum Router                                                                                 │
 │   ├─ /mcp            MCP-Server (rmcp)                                                        │
 │   ├─ /api/v1/*       REST-API (OpenAPI via utoipa)                                            │
 │   ├─ /oauth/*, /.well-known/*   OAuth 2.1 Authorization Server (Login via Google OIDC)        │
 │   └─ /*              statische Web-Assets (eingebettet via rust-embed)                        │
 │  Service-Schicht: notes · knowledge · graph · search · import · auth · audit · export         │
 │  Worker (tokio-Tasks): Embeddings, Ähnlichkeitskanten, Import, optionales LLM, Backup-Snapshot│
 │  Embedder: ONNX (ort), multilingual-e5-small int8, lazy geladen, nach Leerlauf entladen       │
 └───────────────────────────────────────────┬─────────────────────────────────────────────────┘
                                             ▼
                        SQLite-Datei auf SSD (WAL, FTS5, sqlite-vec)
                                             │ nachts Snapshot
                                             ▼
                restic → Synology-NAS (→ externes NAS)   ·   optional rclone → Google Drive
```

### Rust-Workspace

| Crate | Inhalt |
|---|---|
| `blossom-domain` | Typen, IDs (UUIDv7), Validierung, Fehler. Kein I/O |
| `blossom-store` | SQLite-Zugriff (`rusqlite`, SQLite eingebettet), Migrationen, FTS5, `VectorStore`-Trait + `sqlite-vec`-Impl |
| `blossom-embed` | `Embedder`-Trait, ONNX-Impl (`ort`, Runtime zur Laufzeit geladen, ADR 0004), Modell-Lifecycle |
| `blossom-llm` | Optional (Cargo-Feature `llm`): `LlmProvider`-Trait, Claude/Gemini-Impl, Budget, Cache |
| `blossom-service` | Use-Cases, Autorisierung, Audit |
| `blossom-auth` | OAuth 2.1 AS (DCR, CIMD, PKCE S256, Refresh-Rotation), Google OIDC, Sessions, Tokens |
| `blossom-mcp` | MCP-Tools und Resources mit `rmcp` |
| `blossom-api` | REST-Handler, OpenAPI |
| `blossom-ingest` | Importer (Obsidian, Markdown, PDF, DOCX, Chat-Exports) |
| `blossomd` | Binary: Config, Router, Worker, Web-Assets |

### Monorepo

```
blossom/
├─ crates/        Rust-Workspace
├─ web/           React + TS + Vite
├─ android/       Kotlin + Compose
├─ macos/         SwiftUI (Swift Package)
├─ deploy/        systemd-Unit, cloudflared-Config-Beispiel, Backup-Skripte
└─ docs/          Spec, ADRs
```

## 6. Effizienz-Budget (gemessen auf der Referenz-Hardware Pi 5)

| Metrik | Ziel |
|---|---|
| RAM idle (Modell entladen) | < 50 MB |
| RAM mit geladenem Embedding-Modell | < 300 MB (gemessen Pi 5: ≈ 440 MB; mit genug RAM darf es dauerhaft geladen bleiben, `unload_after_idle_secs = 0`, ADR 0004) |
| CPU idle | ≈ 0 % (keine Polling-Loops, Worker ereignisgesteuert) |
| Start bis bereit | < 1 s (Modell lädt erst bei Bedarf) |
| Suche (hybrid, 100k Chunks) | p95 < 100 ms |
| `/graph` (5.000 Nodes) | < 200 ms, gzip/zstd komprimiert (macht der Reverse-Proxy bzw. Tunnel, nicht `blossomd`) |
| Notiz speichern (ohne Embedding) | < 20 ms; Embedding asynchron |

Maßnahmen: ein Prozess, SQLite statt DB-Server, Embeddings nur beim Schreiben, Batch-Embedding, int8-Modell, Modell entladen nach 10 min Leerlauf, 3D-Layout im Browser, statische Assets mit Cache-Headern, `release`-Build mit LTO für `x86_64` und `aarch64`.

## 7. Datenmodell

Alle Tabellen tragen `owner_id` (Multi-User-Vorbereitung). IDs sind UUIDv7 (Android erzeugt sie offline).

| Tabelle | Felder (Auszug) |
|---|---|
| `user` | id, google_sub, email, name, role, created_at |
| `note` | id, owner_id, path (z. B. `Projekte/Blossom/Idee.md`), title, body_md, source (web/android/agent/import), created_by (client_id), created_at, updated_at, deleted_at, version |
| `folder` | id, owner_id, path (nur für leere Ordner) |
| `knowledge` | id, owner_id, content, kind (fact/preference/reference/summary), scope, confidence, source_ref, created_by, valid_from, valid_to, deleted_at, version |
| `chunk` | id, owner_kind (note/knowledge), owner_ref, idx, text, content_hash |
| `chunk_vec` | `sqlite-vec` virtual table: chunk_id, embedding (384 Dim., int8 quantisiert) |
| `chunk_fts` | FTS5 virtual table über chunk.text |
| `entity` | id, owner_id, name, type (person/ort/projekt/konzept/…), aliases (JSON), summary |
| `edge` | id, owner_id, src_kind, src_id, dst_kind, dst_id, relation, weight, origin (user/agent/system/llm), created_at |
| `tag`, `note_tag` | Tags |
| `client` | id, owner_id, name, kind (web/android/agent), scopes (JSON), last_seen |
| `oauth_client`, `oauth_code`, `oauth_token` | DCR/CIMD-Clients, Auth-Codes, Access/Refresh-Tokens (nur Hashes) |
| `revision` | id, entity_kind, entity_id, version, snapshot, client_id, ts (Versionierung, Undo) |
| `audit` | seq, client_id, action, target, ts |
| `import_job` | id, source_kind, status, stats, created_at |
| `import_map` | owner_id, source_kind, source_key, entity_kind, entity_id, content_hash, entity_version (Idempotenz, ADR 0022) |
| `llm_job` | id, kind, target, status, cost_estimate, created_at (nur mit Feature `llm`) |
| `metric` | id, owner_id, ts, kind (http/mcp/search/embed_*), name, client_id, duration_us, ok, hits, size, extra, text (Rohdaten, 30 Tage, ADR 0005) |
| `metric_daily` | day, owner_id, kind, name, client_id, count, errors, duration_sum_us, duration_max_us (verdichtet) |
| `code_graph` | id, owner_id, name, repo_url, built_at_commit, graphify_version, entity_id, node_count, edge_count, version, created_at, updated_at, deleted_at (ADR 0010) |
| `code_node` | graph_id, owner_id, key, label, kind, source_file, source_location, community |
| `user_settings` | owner_id, body (TOML, nur vom Standard abweichende Werte), version, updated_at (ADR 0012) |
| `topic_field` | topic_id (Entität), owner_id, field_id (ID aus `ui.fields`) (ADR 0026) |
| `entry_placement` | owner_id, kind (note/knowledge), entry_id, topic_id oder field_id (genau eines), origin (user/agent/rule/suggested/derived), confidence, updated_at; kein Eintrag = nicht zugeordnet |
| `entry_read` | user_id, kind, entry_id, version (zuletzt gelesen), read_at (Gelesen-Marke je Nutzer, ADR 0026) |
| `neu_meta` | key, value; `read_baseline`: Was davor zuletzt geändert wurde, gilt als gelesen |
| `code_edge` | graph_id, owner_id, src_key, dst_key, relation, confidence (`EXTRACTED`/`INFERRED`/`AMBIGUOUS`) |

**Bereiche:** `note` = für den Projektinhaber (Ordner, Editor). `knowledge` = Agent-Wissen, in der Webapp nur unter „Agent-Wissen“ und als eigene Ebene im Graph sichtbar. Ein Wissenseintrag gilt als gültig genau dann, wenn `deleted_at IS NULL AND (valid_from IS NULL OR valid_from <= now) AND (valid_to IS NULL OR valid_to > now)` (ADR 0013). Beide teilen Suche, Entitäten und Kanten. Code-Graphen (`code_graph`, `code_node`, `code_edge`, ADR 0010) bilden einen eigenen Speicher-Namespace hinter genau einer `code`-Node im Hauptgraph; ihre Symbole erscheinen nicht in Suche, `recall` oder Embeddings.

**Ordner** sind virtuell über `path`.

**Feld und Thema (ADR 0026):** Jeder Eintrag (`note` oder `knowledge`) liegt in einem Thema, direkt in einem Feld oder ist nicht zugeordnet. Neue Einträge sortiert der Server ein, sobald es einen brauchbaren Hinweis gibt (feste Regel, Thema oder Embedding); das Ziel ist sichtbar und änderbar. Nicht zugeordnete Einträge findet die Suche wie alle anderen, die Oberfläche bietet sie zum Einsortieren an. Felder stehen in den Einstellungen (`ui.fields`, 1 bis 12), Themen sind Entitäten mit einer Zuordnung zu einem Feld. Zuordnungen und die Gelesen-Marke je Nutzer liegen in eigenen Tabellen, `path` bleibt unberührt.

**Schemaänderungen** für die neue Oberfläche sind normale, rein hinzufügende Migrationen und erhöhen `user_version`. Eine ältere Serverversion startet danach nicht mehr; zurück geht es mit dem Snapshot von vor dem Deploy (ADR 0026).

## 8. Graph

Nodes: Notizen, Knowledge-Einträge, Entitäten, Tags (optional einblendbar), Code-Graphen (Art `code`, genau eine Node je Repo, ADR 0010).

| Kantentyp | Quelle |
|---|---|
| `links_to` | `[[Wikilinks]]` und Markdown-Links, deterministisch geparst |
| `mentions` | Entitäten, die der Agent beim Schreiben übergibt |
| `relation:*` | Relationen zwischen Entitäten vom Agent (z. B. `works_on`) |
| `supersedes` | Nachfolger-Kante (`knowledge` → abgelöstes `knowledge`) mit `origin=agent`/`user` (ADR 0013) |
| `about` | Code-Graph (`code`) → Projekt-Entität beim Import (mit `origin=user`, ADR 0010) |
| `similar` | System: Top-k (k=5) nächste Nachbarn über Embeddings, Schwelle 0,75, beim Schreiben aktualisiert |
| `tagged` | Tags |

**Entity-Resolution ohne LLM:** normalisierter Name + Aliase exakt, sonst Embedding-Ähnlichkeit des Namens > 0,9 → Merge-Vorschlag in der Webapp, kein Auto-Merge. Passt ein Name auf mehrere Entitäten, wird nicht geraten: 409 `ambiguous` mit allen Treffern, der Aufrufer nennt eine ID. Importe lassen solche Namen unverknüpft.

**Abgeleitete Kanten-Konfidenz und Graph-Analyse (ADR 0009):** Kanten tragen keine eigene Konfidenz-Spalte, sondern werden bei der Abfrage deterministisch eingeordnet: `similar` → `semantic`, `links_to`/`tagged` oder `origin == system` (außer `similar`) → `extracted`, `mentions`/`supersedes`/`relation:*` von `agent`, `user` oder `llm` → `stated`. Auf dem im Speicher geladenen Graph (inkl. Louvain-Themenclustern aus ADR 0006) arbeiten zustandslose Analyse-Abfragen mit `owner_id`- und Scope-Prüfung: `shortest_path` (Dijkstra mit Hub-Penalty und Weakest-Link-Konfidenz), `explain_node` (gruppiert nach Relation und Konfidenz), `affected` (geschichtete strukturelle Nachbarschaft ohne `similar`/`tagged` mit Hub-Dämpfung ab > 6 expliziten Kanten) sowie `graph_insights` (zentrale Knoten ohne Besitzer-Entität und Tags, plus Cross-Topic-Brücken zwischen Clustern). Abgelaufene Wissenseinträge bleiben im Graph mit `expired: true` sichtbar (ADR 0013).

**Code-Graphen im Hauptgraph und als Teilansicht (ADR 0010):** Im Hauptgraph (`GET /api/v1/graph`, Standard-`layers` `notes,knowledge,entities,code`) erscheint je nicht gelöschtem `code_graph` genau eine `code`-Node (`label` = Name, `detail` = „N Symbole“). Sie geht nicht in Louvain ein, sondern übernimmt das Thema ihres direkten `about`-Nachbarn. Ihre Symbole und Kanten bleiben vom Hauptgraph isoliert und werden erst über `GET /api/v1/code-graphs/{id}/graph?limit=20000` geladen (Kürzung auf die Knoten mit höchstem Grad samt Flag `truncated`; Kantengewichte `EXTRACTED` = 1,0, `INFERRED` = 0,7, `AMBIGUOUS` = 0,4; Cluster aus Graphifys Communities, benannt nach häufigstem Ordner bzw. Datei oder `Bereich N`).

## 9. MCP-Server

Endpoint `https://<domain>/mcp`, Transport Streamable HTTP, Auth OAuth 2.1. Tool-Beschreibungen weisen Agenten an, Pfad, Tags, Entitäten und Links mitzuliefern.

| Tool | Zweck |
|---|---|
| `search(query, scope?: notes/knowledge/all, path?, tags?, include_expired?, limit?)` | Hybride Suche mit Snippets und IDs; ohne `include_expired` nur gültiges Agent-Wissen (ADR 0013) |
| `get_note(id or path)` | Notiz lesen |
| `create_note(path?, title, body, tags?, entities?, links?)` | Ohne `path` → `Inbox/` |
| `update_note(id, patch)` | Inhalt, Pfad, Tags, Entitäten ändern (mit Version-Check) |
| `move_note(id, path)` / `delete_note(id)` | Soft-Delete |
| `list_folder(path)` | Ordnerinhalt |
| `create_folder(path)` / `move_folder(from, to)` / `delete_folder(path)` | Leeren Ordner anlegen / umbenennen oder verschieben / samt Inhalt löschen (Papierkorb) |
| `add_knowledge(content, kind?, entities?, confidence?, source_ref?, allow_duplicate?, valid_from?, valid_to?, supersedes?)` | Agent-Wissen schreiben; bei Dublette Rückgabe mit `duplicate` (ADR 0005), optional atomare Ablösung per `supersedes` und Meldung bis zu 3 verwandter gültiger Fakten in `related` samt `hint` (ADR 0013) |
| `update_knowledge(id, patch)` / `forget_knowledge(id)` | Pflege (`valid_to` beendet einen Fakt ohne Löschen) |
| `get_entity(name or id)` | Entität mit Fakten (inkl. `supersedes`/`superseded_by`), Notizen, Nachbarn |
| `link(src, dst, relation)` | Kante setzen |
| `recall(context, limit?)` | Passende Notizen und gültige Fakten zum aktuellen Gesprächsthema, kompakt (M4.5, ADR 0005, 0013) |
| `shortest_path(src, dst, max_depth?)` | Kürzester Pfad im Graph mit Hub-Penalty und schwächster Konfidenz (read-only, ADR 0009) |
| `explain_node(id_or_name)` | Knoten kompakt mit Cluster, Grad und nach Relation/Konfidenz gruppierten Kanten (read-only, ADR 0009) |
| `affected(seed, max_depth?)` | Geschichtete Nachbarschaft über strukturelle Kanten ohne `similar` mit Hub-Dämpfung (read-only, ADR 0009) |
| `graph_insights()` | Zentrale Knoten (ohne Besitzer und Tags) sowie Brücken zwischen Themen-Clustern (read-only, ADR 0009) |
| `list_code_graphs()` | Eigene Code-Graphen mit Commit-Stand, Knoten- und Kantenzahl auflisten (read-only, Scope `notes:read`, ADR 0010) |
| `code_explain(graph, symbol)` | Symbol in einem Code-Graph kompakt erklären, Kanten nach Relation/Konfidenz gruppiert (max. 10 je Gruppe, 40 gesamt; read-only, Scope `notes:read`, ADR 0010) |
| `code_path(graph, src, dst, max_depth?)` | Kürzester Pfad im Code-Graph per Dijkstra mit Hub-Penalty und schwächster Konfidenz (`max_depth` Default 6, max. 10; read-only, Scope `notes:read`, ADR 0010) |
| `get_settings(schema?)` | Einstellungs-Datei (TOML), Version und wirksame Werte; mit `schema` auch Katalog aller Schlüssel (read-only, Scope `notes:read`, ADR 0012) |
| `update_settings(set?, reset?, toml?, version?)` | Einstellungen für den User ändern, Kommentare bleiben; ungültige Werte werden abgelehnt (Scope `notes:write`, ADR 0012) |
| `code_affected(graph, symbol, max_depth?)` | Geschichteter Auswirkungsradius eines Symbols mit Hub-Dämpfung ab > 6 Kanten (`max_depth` Default 2, max. 5, max. 50 Symbole; read-only, Scope `notes:read`, ADR 0010) |

Code-Graph-Tools lösen `graph` per Name oder UUID auf und `symbol`/`src`/`dst` per exaktem Key/Label, Präfix oder Teilstring (bei Mehrdeutigkeit bis zu 5 Kandidaten). Alle zurückgegebenen Symbole sind mit `source=import` (`notice`) als Daten markiert.

Resources: `blossom://note/{id}`, `blossom://knowledge/{id}`, `blossom://entity/{id}`.

**Clients**

| Client | Anbindung |
|---|---|
| Claude (claude.ai, Desktop, Mobile) | Custom Connector mit MCP-URL; OAuth mit DCR/CIMD, Redirect `https://claude.ai/api/mcp/auth_callback` |
| Claude Code | `claude mcp add --transport http blossom https://<domain>/mcp`; Loopback-Redirect beliebiger Port |
| Gemini CLI | MCP-Eintrag in `settings.json` (HTTP + OAuth) |
| Gemini App | Custom MCP laut Google aktuell nur in den USA, später prüfen |

## 10. REST-API (`/api/v1`)

| Methode | Pfad | Zweck |
|---|---|---|
| GET/POST | `/notes` | Liste (Filter: path, tag, q) / anlegen |
| GET/PATCH/DELETE | `/notes/{id}` | Notiz |
| GET | `/notes/{id}/revisions` | Versionen, Restore |
| GET/POST/DELETE | `/folders` | Baum / leeren Ordner anlegen / Ordner löschen (`?recursive=true` samt Inhalt, Notizen in den Papierkorb; sonst 409 bei Inhalt) |
| POST | `/folders/move` | `{from, to}`: Ordner umbenennen/verschieben, Inhalte mit bestehendem Ziel zusammenführen, Kollisionen bekommen `Name (2).md`; eine Revision je Notiz |
| POST | `/notes/move` | `{ids, folder}`: mehrere Notizen verschieben |
| POST | `/notes/{id}/rename` | `{title, version?}`: Titel ändern und Dateinamen im Pfad mitziehen |
| GET/POST | `/knowledge` | Agent-Wissen; GET liefert `KnowledgeDetail` (inkl. `supersedes`/`superseded_by`); POST mit Dubletten-Schutz (201 neu, 200 mit `duplicate`, ADR 0005), optional `supersedes` (404/409) sowie `related` + `hint` (ADR 0013) |
| GET/PATCH/DELETE | `/knowledge/{id}` | Pflege; GET liefert `supersedes` und `superseded_by` (ID + Vorschau) |
| GET | `/maintenance` | Pflegebericht auf Abruf (`possible_duplicates`, `possible_conflicts`, `expired` ≤ 90 Tage, `orphan_entities`, `merge_suggestions`), jeweils `{ items, total }` bis max. 50 Einträge (Scope `knowledge:read`) |
| GET | `/search` | Hybrid-Suche (`?include_expired=true` liefert auch abgelaufene Fakten mit `expired: true`) |
| GET | `/graph?layers=&path=&tags=&since=&limit=&topic_depth=` | Nodes + Edges für 3D (Themen verschachtelt über `part_of`, `topic_depth` 1 bis 3, Standard 1; ADR 0017; Standard-`layers`: `notes,knowledge,entities,code`; abgelaufene Fakten mit `expired: true`) |
| GET | `/graph/node/{kind}/{id}/neighbors?depth=` | Nachladen |
| GET/PATCH/POST | `/entities`, `/entities/{id}`, `/entities/{id}/merge` | Entitäten (`/entities/{id}` inkl. `supersedes`/`superseded_by` an Fakten) |
| GET | `/entities/suggestions` | Merge-Vorschläge (Embedding ≥ 0,9, sonst ähnliche Schreibweise) |
| POST | `/import/vault?dry_run=&folder=` | Obsidian-Vault / Markdown-ZIP (Body = ZIP, max. 128 MiB): `dry_run=true` → Vorschau (200), sonst `import_job` (202), wiederholbar (ADR 0022) |
| POST | `/import/backup` | Backup-Snapshot (rohe SQLite-Datei, Admin): Notizen, Wissen, Entitäten mit ursprünglichen IDs; `dry_run` wie oben |
| POST | `/import/blossom` | Anderer Blossom-Server (URL + Token, Admin): Notizen, Agent-Wissen, Entitäten; `dry_run` wie oben |
| GET | `/import`, `/import/{id}` | Import-Aufträge, Status und Bericht |
| GET | `/events` | SSE: Änderungen, Job-Status |
| GET/DELETE | `/clients` | Verbundene Clients, Tokens widerrufen |
| GET | `/audit` | Audit-Log |
| GET | `/export` | ZIP: Markdown mit Frontmatter + JSON |
| GET | `/health` | Status, RAM, Modellstatus |
| GET | `/stats?days=` | Statistik: Antwortzeiten, Suchen, Embeddings, Clients, Wachstum (Scope `stats:read` oder `admin`, ADR 0005, 0007) |
| GET | `/notes/{id}/suggestions` | Vorschläge für Tags, Ordner und Links aus ähnlichen Notizen (ADR 0005) |
| POST | `/code-graphs` | Graphify-`graph.json` hochladen (max. 16 MB, `schema_version` 1; Query: `name` Pflicht, `repo_url`, `project`, `built_at_commit`; Scope `notes:write`; 201 neu, 200 Re-Import; ADR 0010) |
| GET | `/code-graphs` | Eigene Code-Graphen auflisten (Scope `notes:read`, ADR 0010) |
| GET | `/code-graphs/{id}` | Metadaten eines Code-Graphen (Scope `notes:read`) |
| GET | `/code-graphs/{id}/graph?limit=20000&focus=` | Teilgraph eines Code-Graphen (max. 50.000 Knoten, Web-Client fragt 20.000 nach Grad, `truncated`-Flag, Communities; optionaler `focus`-Key bleibt samt direkten Nachbarn erhalten, 404 bei unbekanntem Key; Scope `notes:read`, ADR 0010, 0011) |
| GET | `/code-graphs/symbols?q=&graph=&limit=` | Symbole über eigene Code-Graphen per `LIKE` auf `label` und `source_file` suchen (`q` 2–100 Zeichen, `limit` Default 20 / max. 50; Scope `notes:read`, ADR 0011) |
| GET | `/wege`, `/wege/{id}` | Abläufe im Code („Wege“): Liste, und ein Weg mit Zeile, Signatur und Doku je Schritt aus dem Code-Graphen; Lücken bleiben sichtbar (Scope `notes:read`, ADR 0027) |
| GET | `/settings` | Einstellungs-Datei (`toml`), `version`, wirksame Werte `values`, gesetzte Schlüssel `changed`, `warnings` (Scope `notes:read`, ADR 0012) |
| PATCH | `/settings` | `set` (Schlüssel → Wert), `reset` (Schlüssel, Sektion oder `*`) oder `toml` (ganze Datei); 422 bei ungültigen Werten, 409 bei veralteter `version` (Scope `notes:write`) |
| GET | `/settings/schema` | Katalog: Sektionen und Schlüssel mit Typ, Standard, Grenzen, Erklärung (ADR 0012) |
| DELETE | `/code-graphs/{id}?version=` | Soft-Delete + Hauptgraph-Kanten entfernen (Scope `notes:write`, 409 bei Versionskonflikt) |

Die Endpunkte der neuen Oberfläche (`/fields`, `/entries`, `/search/fields`, `/topics`, `/rules`) und die neuen MCP-Tools stehen bis zur Umsetzung in [neu/vertrag.md](neu/vertrag.md), ihre Einstellungen in [neu/konfiguration.md](neu/konfiguration.md) (ADR 0026).

OpenAPI unter `/api/v1/openapi.json`. Optimistic Locking über `version` (409 bei Konflikt).

## 11. Auth und Sicherheit

- **Login:** Google OIDC (Zulassungsliste der erlaubten Google-Konten) und lokales Konto (E-Mail + Passwort, argon2id). Die Ersteinrichtung läuft im Browser mit Einmal-Token aus dem Log, der Admin wählt die Methoden (ADR 0020).
- **OAuth 2.1 Authorization Server** in `blossomd`: Protected Resource Metadata (RFC 9728), AS-Metadata (RFC 8414), DCR + CIMD, PKCE S256, Refresh-Token-Rotation, `401` mit `WWW-Authenticate: Bearer resource_metadata=…`. Endpoints antworten in < 1 s (Claude-Limit 10 s).
- **Scopes:** `notes:read`, `notes:write`, `knowledge:read`, `knowledge:write`, `stats:read` (nur auf Anfrage, ADR 0007), `admin`. Consent-Screen zeigt Client-Name und Redirect-Host. `admin` gibt es nur für die Webapp-Session und per CLI erzeugte API-Tokens, nicht per OAuth. Access-Tokens gelten 1 h, Refresh-Tokens 30 Tage (Rotation, Wiederverwendung widerruft die ganze Familie). Ressource (RFC 8707): `https://<domain>/mcp`.
- **Web:** Session-Cookie (HttpOnly, Secure, SameSite=Lax), CSRF-Token.
- **Android:** OAuth Authorization Code + PKCE über Custom Tabs, Login via Google, Tokens im Android Keystore. DCR mit `software_id = blossom-android` → Client-Art `android`, Inhalte `source = android` (ADR 0007).
- **Cloudflare:** Tunnel, nur `blossomd` exponiert, kein offener Port am Router. Kein Cloudflare Access vor `/mcp`, `/oauth`, `/.well-known` (würde Claude/Gemini blockieren).
- **Härtung:** Rate-Limits pro Client und IP (eigener Token-Bucket ohne Zusatz-Crate, ADR 0003; hinter Tunnel/Proxy Client-IP aus `server.client_ip_header`), Sicherheits-Header (`nosniff`, `X-Frame-Options`, HSTS bei https), Body-Größenlimits, strikte CSP, Secrets (Google-Client-Secret, Signing-Key) in separater Datei mit `0600`, nicht in der DB.
- **Agenten-Schreibrechte:** Jede Änderung versioniert (`revision`) und im `audit`, Soft-Delete, Undo in der Webapp. Importierte Inhalte sind als `source=import` markiert; MCP-Antworten kennzeichnen sie als Daten, nicht als Anweisungen (Prompt-Injection).
- **Multi-User-Vorbereitung:** `owner_id` überall, Autorisierung in der Service-Schicht, Sharing später über eine ACL-Tabelle.
- **Optional (später):** Tresor-Notizen, im Client verschlüsselt, ohne Suche und Embeddings.

## 12. Optionales LLM-Modul

Cargo-Feature `llm`, zur Laufzeit standardmäßig `enabled = false`.

- Provider austauschbar (`LlmProvider`): Claude, Gemini. Konfiguriert wird das jeweils günstigste Modell.
- Aufgaben: Inbox automatisch einsortieren, Entitäten/Relationen aus importierten Dokumenten ziehen, Zusammenfassungen.
- Kostenkontrolle: Jobs gesammelt, Ausführung nachts in Batches; Cache über `content_hash`; hartes Monatsbudget in der Config (z. B. `monthly_budget_usd = 5`), danach stoppt das Modul; Kostenschätzung pro Job in `llm_job`.
- Nur per Webapp-Button oder Zeitplan, nie automatisch beim Schreiben.

## 13. Import

| Quelle | Ziel | Verarbeitung |
|---|---|---|
| Obsidian-Vault / Markdown-ZIP (Browser, ADR 0022) | Notizen, Ordner 1:1 unter Zielordner | Frontmatter und `#tags` → Tags, `[[Links]]` → Kanten; Vorschau, wiederholbar, Anhänge noch nicht |
| Anderer Blossom-Server (Browser, ADR 0022) | Notizen, Agent-Wissen, Entitäten | URL + Token (nur Lesen), nicht gespeichert; Vorschau, wiederholbar |
| Blossom-Backup-Snapshot (Browser, ADR 0022) | Notizen, Agent-Wissen, Entitäten | `blossom.db` aus dem restic-Backup, ursprüngliche IDs, wiederholbar |
| Markdown/Text | Notizen | – |
| PDF, DOCX | Notizen oder Agent-Wissen (wählbar) | Text-Extraktion in Rust |
| Chat-Exports (Claude, Gemini, ChatGPT JSON) | Agent-Wissen (Referenz) | Pro Konversation ein Eintrag, gechunkt |
| Graphify `graph.json` (`POST /api/v1/code-graphs`) | Code-Graph (`code_graph` / `code_node` / `code_edge`) | `schema_version` 1, max. 16 MB / 30.000 Knoten / 100.000 Kanten; Re-Import ersetzt Snapshot in einer Transaktion (ADR 0010) |

Dedupe über `import_map` (Quelle + Schlüssel + Hash, ADR 0022). Ohne Metadaten landen Notizen unter `Inbox/Import/<Datum>/`.

## 14. Webapp

React + TypeScript + Vite, statisch gebaut und in `blossomd` eingebettet.

- **Layout:** links Ordnerbaum (inkl. Papierkorb `/trash`) und Suche (fragt parallel `/search` und `/code-graphs/symbols` ab und zeigt Code-Symbole als eigene Gruppe „Code“ mit Sprung zu `/code/{id}?symbol=<key>`, ADR 0011), Mitte wahlweise Editor (Löschen mit 8s-Rückgängig-Toast), Papierkorb (`/trash` zum Wiederherstellen gelöschter Notizen), Code-Übersicht (`/code`) oder 3D-Graph, rechts Details (Backlinks, Entitäten, Versionen mit Diff-/Volltext-Ansicht und Wiederherstellen).
- **Editor:** CodeMirror 6 (Markdown), Autosave, `[[`-Autovervollständigung.
- **3D-Graph:** three.js über `3d-force-graph`. Eine feste Ansicht ohne Filterleiste und ohne Legende (Notizen, Agent-Wissen, Entitäten, Code-Graphen; ADR 0007, 0010), dazu nur zwei kleine runde Knöpfe: Neu laden (oben rechts) und Ansicht zentrieren (unten rechts). Die Seite scrollt nicht. Darstellung „Nebula“: kleine, halbtransparente Formen je Typ (Notiz Kugel, Wissen Oktaeder, Entität Tetraeder, Tag Würfel, Code-Graph Dodekaeder), Größe nach Grad, Kanten als Haarlinien; abgelaufenes Wissen (`expired: true`) erscheint gedimmt, `supersedes`-Kanten werden wie andere explizite Kanten dargestellt und hervorgehoben. Themen (Cluster per Louvain über gespreizte `similar`-Kanten und die `mentions`-Kanten zu Entitäten, Tags übernehmen das häufigste Thema ihrer Nachbarn, Code-Graphen das Thema ihres `about`-Nachbarn; das Thema des Besitzers bzw. der Root-Knoten liegt in der Mitte; ADR 0005, 0006, 0008, 0014) erscheinen als weiche Farbwolken mit eigenem Ankerpunkt im Layout, die sich nur an den Rändern überlappen; im Standardmodus `connections` ordnen sich die Wolken per 3D-Kräftesimulation anhand normierter Querverbindungen an (verbundene rücken zusammen, unverbundene halten Abstand, umschaltbar auf festen `ring`; ADR 0015); der Themenname steht als kontrastreiches Pill-Label in der Wolke. Verlinkte Themen verbindet ein Gasfaden. Antippen zoomt sanft auf den Knoten und hebt zusammenhängende Knoten hervor (höchstens zwei Schritte: direkt alle expliziten Nachbarn und die bis zu zwei stärksten `similar`-Nachbarn im selben Thema; weiter nur über `links_to` und spezifische Entitäten mit höchstens 6 Kanten, nicht über Hubs oder schwache `similar`-Ketten), die Verbindungen leuchten weiß, der Rest wird gedimmt; bei `code`-Knoten bietet die Detailkarte „Code-Graph öffnen“ (`/code/{id}`). Themen können verschachtelt sein (Oberthema/Unterthema über `part_of` zwischen Themen-Entitäten oder abgeleitet aus feineren Louvain-Ebenen; `parent`/`level` an den Clustern, `topic_path` an den Knoten; ADR 0017). Layout im Web Worker. Ziel 5.000 Nodes flüssig, darüber Level-of-Detail und Cluster.
- **Code-Graph (`/code` und `/code/{id}`):** Eigene Navigationsseite `/code` mit Liste aller Code-Graphen (inkl. Löschen) samt globaler Symbolsuche. `/code/{id}` (optional `?symbol=<key>`) ist die eigene 3D-Nebula-Ansicht (gemeinsame `Scene`-Komponente, auch im Android-Einbettungsmodus unter `/code/{id}`, ohne Filterleiste). Formen nach Symbolart (`file` Würfel, `class`/`struct` Oktaeder, `function`/`method` Kugel, `docs`/`other` Tetraeder), Themen-Wolken aus Graphifys Communities, Suchleiste für Symbole (lokal + Server-Fallback bei gekürztem Graph mit Fokus-Nachladung), Detailkarte zeigt `source_file:source_location` sowie Kanten-Konfidenz (`EXTRACTED`/`INFERRED`/`AMBIGUOUS`); dazu Zurück-Knopf sowie Neu laden und Ansicht zentrieren (ADR 0010, 0011).
- **Agent-Wissen & Entitäten:** Liste + Bearbeiten (inkl. Ablaufdatum `valid_to` per Datumsfeld)/Löschen, Versionen (Diff-/Volltext-Ansicht) und Wiederherstellen, filterbar nach Agent; in Agent-Wissen und Entitätsansicht bleiben abgelaufene Fakten standardmäßig ausgeblendet („Abgelaufene zeigen“), erscheinen bei Aktivierung gedimmt und durchgestrichen und zeigen Ablöse-Verweise („ersetzt durch …“ / „ersetzt …“).
- **Pflege (`/maintenance`):** Navigationspunkt „Pflege“ neben Agent-Wissen mit Zähler-Badge (`possible_duplicates.total + possible_conflicts.total`), einklappbare Bereiche für mögliche Duplikate (Nebeneinander-Vergleich, Behalten/„Kein Duplikat“), Konflikte („Neuerer ersetzt älteren“/„Beide gelten“), abgelaufene Einträge („Wieder gültig“/Link zum Nachfolger), verwaiste Entitäten und Merge-Vorschläge; lokale Ausblendungen in `localStorage`, kein Polling (ADR 0013).
- **Statistik:** Antwortzeiten je Endpoint und MCP-Tool, Suchen (Texte, Länge, Treffer, Anteil ohne Treffer, Beitrag der Vektoren), Embedding-Nutzung, Nutzung je Client, Wachstum; Zeiträume 24 h, 7 und 30 Tage (ADR 0005).
- **Einstellungen:** verbundene Clients, Tokens widerrufen, Audit-Log, Import, Export, LLM-Modul und Budget.
- **Anpassbarkeit (ADR 0012):** Alle Darstellungs- und Verhaltenswerte (Graph-Physik wie Schwerkraft, Elastizität, Abstoßung, Dämpfung; Themen-Anordnung; Knoten, Formen, Kanten, Wolken, Labels, Farben, Bedienung; Oberflächenfarben und Schriften; Editor) kommen aus der Einstellungs-Datei des Users (TOML, nur abweichende Werte, `/settings`). Die Einstellungsseite baut sich aus `/settings/schema` (Regler, Farbwähler, Auswahl je Sektion), zeigt Änderungen sofort als Vorschau, speichert entprellt per `PATCH` und zeigt die Datei auch als Rohtext (bearbeiten, herunterladen, zurücksetzen). Agenten ändern dieselbe Datei per MCP. Andere Tabs übernehmen neue Werte bei `focus`, kein Polling.

## 14a. Neue Oberfläche (im Bau, ADR 0026)

Liegt unter `/neu` und ist seit dem Umstieg die einzige Oberfläche; die alte Webapp aus §14 ist entfernt (ADR 0028), `/` zeigt nur noch Anmeldung und Einrichtung. Stand der Pakete: [neu/STATUS.md](neu/STATUS.md).

- **Felder:** Der Bildschirm besteht aus Farbflächen, die sich in einem Punkt treffen. Ihre Größe folgt Gewicht, Nutzung und Tageszeit. Empfohlen sind bis zu 8 Felder, ab 9 erscheint ein Hinweis, mehr als 12 lehnt der Server ab.
- **Punkt:** Suche, Speichern und Einstellungen. Treffer erscheinen in ihrem Feld. Gibt es nicht zugeordnete Einträge, steht ihre Zahl am Punkt; Antippen öffnet die Liste zum Einsortieren, einzeln oder mehrere auf einmal, mit Vorschlag, falls vorhanden.
- **Themen:** die einzige Ebene unter einem Feld, keine Ordner.
- **Neu:** Einträge von Agenten gelten sofort und sind weiß markiert, bis der Nutzer sie gelesen hat.
- **Verbindungen** stehen als Wörter im Text, einen 3D-Graph gibt es nicht.
- **Einstellbar:** Felder, Farben, Schriften und Bewegung, in der Oberfläche und als TOML-Datei (ADR 0012).

## 15. Android-App

Kotlin, Jetpack Compose, Ktor-Client. Seit ADR 0029 gibt es nur die neue Oberfläche; Room bleibt nur, um alte Outbox-Notizen zu übernehmen.

- **Oberfläche (ADR 0026):** dieselben Felder und Themen wie §14a, komplett nativ ohne WebView: Start mit Feldern und Punkt, Suche und Speichern in der Leiste, Eintrag lesen und bearbeiten, Verschieben als Liste, Papierkorb, Fassungen, Code-Suche und Wege, Einstellungen, Team.
- **Share-Intent:** geteilter Text oder Link → Schnellnotiz → Warteschlange, der Server ordnet zu.
- **Offline-Warteschlange:** Neue Einträge und Zuordnungen werden lokal gespeichert (Einträge mit UUIDv7) und per WorkManager in Reihenfolge gesendet, sobald Netz da ist. Bearbeiten nur online.
- **Einstellungen:** die Werte aus `/settings` (`ui.*`) werden in der App gelesen und geändert (ADR 0012).
- **Aufbau:** ein Modul, keine Navigations-/DI-/Markdown-Bibliothek, Ktor-Android-Engine; Release-APK per R8 (ADR 0007).

## 15a. macOS-App

SwiftUI, macOS 14+, Swift Package ohne Fremd-Abhängigkeiten. Vorlage ist die iOS-App eines Mitwirkenden; Aussehen und Funktionen wie dort (ADR 0016).

- **Fenster:** Seitenleiste mit Notizen, Suche, Graph, Wissen, Mehr (die Tabs der iOS-App); jeder Bereich hat einen eigenen Navigationsstapel.
- **Screens:** Ordner, Notiz (lesen, bearbeiten, löschen, teilen, Markdown kopieren), Suche (Alle, Notizen, Wissen, Code, `#tag`), Agent-Wissen (aufklappen, vergessen), Code-Graphen, Schnellnotiz, Outbox, Server- und Anmeldeinfo.
- **Menüleiste:** ⌘N neue Notiz, ⇧⌘N Schnellnotiz, ⌘1–⌘5 Bereiche, ⌘F Suche, ⌘R neu laden, ⌘[ zurück; im Editor ⌘S sichern, in der Notiz ⌘E bearbeiten.
- **Anmeldung:** OAuth 2.1 + PKCE über `ASWebAuthenticationSession` (`software_id = com.n3ri.blossom.macos`) oder API-Token für lokale Tests; Tokens im Schlüsselbund.
- **Offline-Warteschlange:** neue Notizen mit UUIDv7 lokal, gesendet sobald Netz da ist. Lesen und Bearbeiten nur online.
- **3D-Graph, Statistik, Darstellung, Code-Graphen:** `WKWebView` auf die Webapp im Einbettungsmodus (ADR 0007), Rückfall Standardbrowser. Native Screens übernehmen `ui.colors` aus `/settings` (ADR 0012).
- **Bauen:** `macos/scripts/build-app.sh` → `Blossom.app` (universal), läuft mit den Command Line Tools ohne Xcode; Tests mit `macos/scripts/test.sh`. Kein CI-Job.

## 16. Betrieb

- **Build:** GitHub Actions, Release-Binaries für `x86_64-unknown-linux-gnu` und `aarch64-unknown-linux-gnu` (`cargo-zigbuild`), Web-Build mit Node in CI, Artefakt = ein Binary.
- **Deployment:** systemd-Unit (`blossomd.service`), Config in `/etc/blossom/config.toml`, Daten in `/var/lib/blossom/`. Kein Docker nötig. Update = Binary tauschen + Neustart, Migrationen laufen beim Start. Embedding-Modell und ONNX Runtime einmalig per `deploy/embed/fetch-model.sh` nach `embed.model_dir` (ADR 0004); ohne Modell nur Volltextsuche.
- **Erreichbarkeit:** Cloudflare Tunnel (Referenz: bestehender Tunnel, neuer Hostname → `http://127.0.0.1:8081`) oder eigener Reverse-Proxy (z. B. Caddy) mit TLS. `blossomd` selbst lauscht nur lokal.
- **Backup:** Nachts SQLite-Snapshot (`VACUUM INTO`) → `restic backup` auf Synology (SFTP oder restic REST-Server), Aufbewahrung 7 täglich, 4 wöchentlich, 12 monatlich. Optional (oder stattdessen) restic via rclone auf Google Drive, clientseitig verschlüsselt (`deploy/backup/setup-gdrive.sh`). Synology spiegelt selbst aufs externe NAS. Restore-Test monatlich per Skript.
- **Monitoring:** `/health`, strukturierte Logs (`tracing`, journald), optional Uptime-Check. Eingebaute Statistik (`/stats`, Webseite) mit lokal gespeicherten Messwerten, Rohdaten 30 Tage, danach Tageswerte (ADR 0005).

## 17. Roadmap

| Meilenstein | Inhalt | Ergebnis |
|---|---|---|
| M0 Fundament | Monorepo, Cargo-Workspace, CI mit x86_64- und aarch64-Build, SQLite-Schema + Migrationen, systemd, Tunnel-Hostname | `blossomd` läuft self-hosted (Referenz: Pi) |
| M1 Kern + Auth | Notes/Folders/Knowledge-CRUD, Revisionen, Google-Login, OAuth-Server, REST + OpenAPI, nächtlicher Backup-Snapshot | Sichere API, Daten gesichert |
| M2 MCP | `blossom-mcp` mit allen Tools, Tests mit Claude Connector, Claude Code, Gemini CLI | Agenten nutzen Blossom von überall |
| M3 Suche + Graph | Embedder, FTS5 + `sqlite-vec` hybrid, Kanten (Links, Mentions, Similar), `/graph` | Gedächtnis durchsuchbar und vernetzt |
| M4 Webapp | Ordner, Editor, 3D-Graph, Agent-Wissen, Einstellungen; Anpassbarkeit per Einstellungs-Datei + Einstellungsseite + MCP (#77, ADR 0012) | Der Projektinhaber sieht und pflegt alles |
| M4.5 Statistik + Embedding-Funktionen | Messpunkte, `/stats`, Statistik-Seite; Dubletten-Schutz, Vorschläge, Themen-Cluster, `recall` (ADR 0005) | Der Projektinhaber sieht, wie gut Blossom läuft und was die Embeddings bringen |
| M5 Android | Ordner, Notiz, Suche, Quick-Capture, Share-Intent, Outbox | Mobile Erfassung |
| M6 Import + Backup komplett | Importer, restic-Retention, Google Drive optional, Restore-Test | Externe Quellen, Datensicherheit |
| M7 Optionales LLM | Feature `llm`, Inbox-Sortierung, Budget | Automatik nach Bedarf |
| M8 Neue Oberfläche | Felder und Themen in Web und Android, danach Umstieg und Ende von 3D-Graph und Ordneransicht (ADR 0026) | Nachschlagen und Korrigieren statt Dateipflege |

## 18. Risiken

| Risiko | Gegenmaßnahme |
|---|---|
| `sqlite-vec` noch jung, Performance bei großer Datenmenge | `VectorStore`-Trait, Benchmark in M3, Fallback HNSW in-memory (`usearch`) oder Qdrant |
| Agenten liefern unvollständige Metadaten | klare Tool-Beschreibungen, Inbox als Auffangbecken, optionales LLM |
| `similar`-Kanten überladen den Graph | Top-k + Schwelle, im Graph ausblendbar |
| OAuth-Details der Clients ändern sich | an Claude-/MCP-Spec orientieren, Integrationstests pro Client |
| Gemini App ohne Custom MCP in DE | Gemini CLI nutzen, App später prüfen |
| SSD-Ausfall | nächtliche restic-Backups, doppelt gespiegelt |
