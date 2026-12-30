<p align="center">
  <img src="web/public/marke/icon-512.png" alt="Blossom logo" width="120">
</p>

<h1 align="center">Blossom</h1>

<p align="center">A self-hosted memory for you and your AI agents.<br>
One Rust binary, one SQLite file, an MCP server for Claude, Gemini and any other agent.</p>

<p align="center">
  <img src="docs/screenshots/start.png" alt="Blossom start screen: six colored fields around one black point" width="90%">
</p>

## What it is

Blossom keeps what you write and what your agents learn about you and your projects in one place. Agents read and write over MCP (with OAuth); you browse and edit everything in the web app and on Android. The server needs no LLM: structure comes from the agents, search comes from full-text and optional local embeddings.

Everything is an **entry**. Entries live in a few colored **fields** (1 to 12, 8 recommended) and in **topics** below them. The size of a field shows how much it matters to you.

## One point for everything

The black point in the middle is search, saving and settings. Type to search across all fields. Press Save and Blossom suggests a field and topic; you can change the target afterwards. Entries can be moved, merged and renamed by list or by dragging.

<p align="center">
  <img src="docs/screenshots/suche.png" alt="Search through the point, hits shown in their field" width="75%">
</p>

## You stay in control

Agents can change any entry, but you decide how far. Rights are set per agent and field, any entry can be locked against agents, and agents cannot create fields or change rules. Every agent write creates a revision and an audit entry, deletes are soft, and concurrent edits are detected (optimistic locking). Imported content is flagged as data in MCP answers to guard against prompt injection.

<p align="center">
  <img src="docs/screenshots/eintrag.png" alt="An entry with the lock, history, edit, move and delete buttons" width="75%">
</p>

Colors, number of fields, fonts and animation curves are adjustable in the settings or in `blossom.toml`, with a history of changes.

## Also in the box

- **Code**: give the server a repository URL and it imports and indexes the code graph (needs Graphify in the image). Code shows up in search, and **Wege** explain a flow step by step in plain language.
- **Teams**: workspaces with members and roles, invites, sharing, sign-in with password, Google or passkey ([ADR 0021](docs/adr/0021-business-workspaces.md)). You can also link a team on another Blossom server and see it in your own interface ([ADR 0030](docs/adr/0030-verbindung-zu-fremder-instanz.md)).
- **Agent threads**: members call agents inside a team thread. An agent can be woken by a signed webhook ([ADR 0031](docs/adr/0031-agent-threads-in-teams.md), [docs/agent-wecker.md](docs/agent-wecker.md)).
- **Import**: Obsidian or Markdown ZIP, another Blossom server, or a backup snapshot. Previewed first, repeatable without duplicates ([ADR 0022](docs/adr/0022-import-aus-mehreren-quellen.md)).
- **Encrypted backup** to Google Drive (restic and rclone built in), set up in the browser under Settings → Backup, runs daily.
- **Efficient**: on a Raspberry Pi 5, under 50 MB RAM idle, near-zero idle CPU, start in under a second. The embedding model loads lazily and unloads after 10 minutes idle.

## Quickstart (Docker)

```bash
docker run -d --name blossom -p 127.0.0.1:8081:8081 -v blossom-data:/data ghcr.io/jakobneri/blossom:latest
docker logs blossom | grep "setup required"    # setup URL and one-time token
```

Open `http://127.0.0.1:8081/setup`, enter the token and create the first admin (email and password, or Google). All data lives in the `blossom-data` volume. The image is multi-arch (linux/amd64, linux/arm64): Linux, Windows and macOS via Docker Desktop, and Raspberry Pi.

For access from outside, put a reverse proxy with HTTPS ([`deploy/Caddyfile.example`](deploy/Caddyfile.example)) or a Cloudflare Tunnel in front and set the public URL. Compose, setup script, backup, code graphs and updates: [deploy/docker/README.md](deploy/docker/README.md). Without Docker there is a systemd unit: [deploy/README.md](deploy/README.md). Images are tagged `v<server version>` and `latest`.

## Apps

<img align="right" src="docs/screenshots/handy.png" alt="The fields on a phone" width="200">

- **Android**: the same interface as the web, with offline saving. APKs are published as GitHub releases tagged `android-v*`; app and server versions are independent.
- **macOS**: SwiftUI app in [macos/](macos).
- **iOS**: in preparation, see [ios/](ios).

<br clear="right">

## Architecture

`blossomd` is one Rust binary (tokio, axum) with REST API, MCP server, OAuth 2.1 server, workers and the embedded web app. Storage is SQLite (WAL) with FTS5 and `sqlite-vec`. The web app is React, TypeScript and Vite, built statically; Node is only needed at build time. Android is Kotlin and Jetpack Compose.

Specification: [docs/spec.md](docs/spec.md). Design decisions: [docs/adr/](docs/adr). The interface: [docs/neu/](docs/neu).

| Folder | Contents |
|---|---|
| [`crates/`](crates) | Rust workspace (`blossomd` and library crates) |
| [`web/`](web) | Web app |
| [`android/`](android), [`macos/`](macos), [`ios/`](ios) | Native apps |
| [`deploy/`](deploy) | Docker, systemd, tunnel and backup setup |
| [`docs/`](docs) | Spec, ADRs, plans |
| [`brand/`](brand) | Logo files |

## Development

```bash
cargo run -p blossomd                # backend
cd web && npm ci && npm run dev      # web app, proxies /api, /oauth, /.well-known to 127.0.0.1:8081
```

Before a PR: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `npm run build && npm run lint` in `web/`. Contributor notes are in [CLAUDE.md](CLAUDE.md).

## License

Source-available under the [Functional Source License 1.1, MIT Future License](LICENSE.md) (FSL-1.1-MIT). You may read, self-host, modify and use it for any purpose except offering a competing product or hosted service. Each version converts to MIT two years after its release.
