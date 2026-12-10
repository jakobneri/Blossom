<p align="center">
  <img src="brand/blossom-logo-rose-dark-512.png" alt="Blossom-Logo" width="160">
</p>

<h1 align="center">Blossom</h1>

<p align="center">Persönliches, self-hosted AI-Gedächtnis.<br>
Für Jakob und seine Agenten (Claude, Gemini) über MCP, mit Webapp (Editor + 3D-Graph), Android- und macOS-App.</p>

---

## Was ist Blossom?

Blossom speichert Notizen und Agent-Wissen an einem Ort. Agenten lesen und schreiben von überall über einen MCP-Server mit OAuth. Jakob sieht und bearbeitet alles in einer Webapp mit Ordnerbaum, Markdown-Editor und 3D-Graph, unterwegs in einer Android-App und am Mac in einer nativen macOS-App. Der Server braucht kein LLM: Struktur liefern die Agenten, Suche und Ähnlichkeit kommen von lokalen Embeddings.

Die vollständige Spezifikation steht in [docs/spec.md](docs/spec.md).

## Architektur in Kürze

- **`blossomd`**: ein Rust-Binary (tokio, axum) mit REST-API, MCP-Server, OAuth-2.1-Server, Workern und eingebetteten Web-Assets.
- **Speicher**: SQLite (WAL) mit FTS5 und `sqlite-vec`.
- **Hosting**: self-hosted auf jedem Linux-Rechner (x86_64 oder aarch64), ein Binary ohne Docker. Referenz-Hardware ist ein Raspberry Pi 5 hinter Cloudflare Tunnel; ein eigener Reverse-Proxy geht genauso. Backups mit restic.
- **Web**: React, TypeScript, Vite, three.js. Statisch gebaut, Node nur zur Build-Zeit.
- **Android**: Kotlin, Jetpack Compose, online-first mit Offline-Outbox für neue Notizen.
- **macOS**: SwiftUI als Swift Package, gleiche Funktionen wie die iOS-App, Graph und Statistik über die eingebettete Webapp.

## Repository

| Ordner | Inhalt |
|---|---|
| [`crates/`](crates) | Rust-Workspace (`blossomd` und Bibliotheks-Crates) |
| [`web/`](web) | Webapp (React + TS + Vite) |
| [`android/`](android) | Android-App (Kotlin + Compose), Gerüst folgt in M5 |
| [`macos/`](macos) | macOS-App (SwiftUI), baut ohne Xcode |
| [`deploy/`](deploy) | systemd-Unit, Config-Beispiele, cloudflared, Backup-Skripte |
| [`docs/`](docs) | Spec und Architecture Decision Records |
| [`brand/`](brand) | Logo-Varianten und Generator |

## Entwicklung

```bash
# Backend
cargo build
cargo run -p blossomd

# Webapp (Dev-Server proxyt /api, /oauth, /.well-known auf 127.0.0.1:8081)
cd web
npm ci
npm run dev
```

Release-Builds (CI baut beide bei Tags `v*` oder manuell):

```bash
cargo zigbuild --release --target x86_64-unknown-linux-gnu -p blossomd
cargo zigbuild --release --target aarch64-unknown-linux-gnu -p blossomd   # z. B. Raspberry Pi
```

## Roadmap

| Meilenstein | Ergebnis |
|---|---|
| M0 Fundament | `blossomd` läuft self-hosted |
| M1 Kern + Auth | Sichere API, Daten gesichert |
| M2 MCP | Agenten nutzen Blossom von überall |
| M3 Suche + Graph | Gedächtnis durchsuchbar und vernetzt |
| M4 Webapp | Jakob sieht und pflegt alles |
| M5 Android | Mobile Erfassung |
| M6 Import + Backup | Externe Quellen, Datensicherheit |
| M7 Optionales LLM | Automatik nach Bedarf |

Details und Aufgaben stehen in den [Milestones](https://github.com/jakobneri/Blossom/milestones).

## Lizenz

Vorerst privat, alle Rechte vorbehalten. Eine Open-Source-Lizenz (voraussichtlich MIT) folgt später.
