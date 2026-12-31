# Blossom: Hinweise für Claude

Persönliches, self-hosted AI-Gedächtnis. Die Spec in `docs/spec.md` ist die Quelle der Wahrheit (Entscheidungen D1 bis D15, Datenmodell, MCP-Tools, REST-API, Roadmap M0 bis M7). Lies den passenden Abschnitt, bevor du etwas baust. Weicht eine Änderung von der Spec ab, lege ein ADR in `docs/adr/` an und passe die Spec im selben PR an.

## Struktur

- `crates/`: Rust-Workspace. Abhängigkeiten zeigen nur nach innen: `blossomd` → `api`/`mcp`/`auth` → `service` → `store`/`embed`/`llm`/`ingest` → `domain`.
- `web/`: React + TypeScript + Vite. Siehe `web/CLAUDE.md`.
- `android/`: Kotlin + Compose. Siehe `android/CLAUDE.md`.
- `macos/`: SwiftUI (Swift Package). Siehe `macos/CLAUDE.md`.
- `deploy/`: systemd, cloudflared, Backup. Siehe `deploy/README.md`.

## Leitplanken

- **Ein Binary** (`blossomd`). Kein zweiter Prozess, kein DB-Server. Docker ist nur eine Verpackung dieses Binarys (`Dockerfile`, `deploy/docker/`).
- **Self-hosted, hardware-neutral:** läuft auf jedem Linux (x86_64, aarch64). Keine Annahmen über Pi, Cloudflare oder Synology im Code; alles Umgebungsspezifische in Config und `deploy/`.
- **Effizienz ist Kernziel** (Maßstab Pi 5): RAM idle < 50 MB, CPU idle ≈ 0 %, Start < 1 s. Keine Polling-Loops, Worker ereignisgesteuert, Embedding-Modell lazy laden und nach 10 min Leerlauf entladen. Neue Abhängigkeiten nur mit Grund; Features schlank halten (`default-features = false`).
- **REST und MCP teilen die Service-Schicht.** Logik gehört in `blossom-service`, nicht in Handler oder Tools.
- **Kein LLM im Server nötig.** Alles LLM-Bezogene nur in `blossom-llm` hinter dem Cargo-Feature `llm`, zur Laufzeit standardmäßig aus.
- **Multi-User/Workspaces:** Jede Tabelle hat `owner_id`, das seit ADR 0021 die `workspace_id` ist (persönlicher Workspace = Nutzer-ID). Autorisierung in der Service-Schicht über `workspace_ctx`.
- **IDs:** UUIDv7 überall (Android erzeugt sie offline).
- **Agenten-Schreibzugriffe:** Jede Änderung erzeugt eine `revision` und einen `audit`-Eintrag. Löschen ist Soft-Delete. Optimistic Locking über `version` (409 bei Konflikt).
- **Prompt-Injection:** Importierte Inhalte (`source=import`) in MCP-Antworten als Daten kennzeichnen.
- **Secrets** nie in DB oder Repo; separate Datei mit Rechten `0600`.

## Konventionen

- Rust: Edition 2024, `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `unsafe` nur lokal mit `#[allow(unsafe_code)]` und Begründung (z. B. `sqlite-vec` laden). Fehler mit `thiserror` in Bibliotheken, `anyhow` nur in `blossomd`. Logging mit `tracing`.
- Migrationen liegen in `blossom-store` und laufen beim Start.
- Tests neben dem Code; Integrationstests pro Crate in `tests/`.
- Sprache: Code, Bezeichner und Commit-Messages auf Englisch, Doku und Spec auf Deutsch.
- Commits im Imperativ, ein Thema pro PR, PR-Vorlage ausfüllen.

## CI und Merge

- **Vor jedem Merge die betroffenen Checks lokal laufen lassen** (Befehle unten). Grün lokal reicht zum Mergen; nicht auf CI warten. Grund: schnell, und ein Merge hängt nicht an GitHub-Störungen (am 30.12.2026 blieben alle Läufe stundenlang `queued`). Das Repo ist öffentlich, Standard-Runner kosten also keine Actions-Minuten.
- Claude darf PRs in diesem Repo selbst mergen (Squash), sobald die lokalen Checks grün sind. Dependabot-PRs ebenso, nach lokalem Check.
- CI läuft nur auf PRs mit passenden Pfaden (`rust.yml`, `web.yml`), nicht auf `main`. `release.yml` (Cross-Builds) nur bei Tags `v*` oder manuell, `release-image.yml` (Docker-Image amd64 + arm64, GitHub-Runner) bei Server-Releases.
- `deploy.yml` rollt Code-Pushes auf `main` über einen self-hosted Runner auf dem Server aus. Ein Merge auf `main` geht also live, sofern der Auto-Deploy nicht pausiert ist (`deploy/README.md`). Bei Server-Änderungen die Version in `Cargo.toml` hochzählen.
- Keine neuen CI-Jobs ohne Grund; bevorzugt Path-Filter, `timeout-minutes`, Caching.

## Texte für andere Modelle

MCP-Anweisungen und Tool-Beschreibungen (`crates/blossom-mcp/src/tools.rs`) und API-Texte lesen auch kleinere und fremde Modelle (Gemini, lokale Modelle über Ollama). Dort Regeln nicht streichen, nur weil neuere Claude-Modelle sie nicht brauchen; Schutzregeln (Prompt-Injection, Soft-Delete, `version`) bleiben ausdrücklich stehen. Texte nennen „den Nutzer“, keinen Namen.

## Befehle

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p blossomd
cd web && npm ci && npm run build && npm run lint
```
