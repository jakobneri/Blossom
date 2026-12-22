<p align="center">
  <img src="brand/blossom-logo-rose-dark-512.png" alt="Blossom logo" width="160">
</p>

<h1 align="center">Blossom</h1>

<p align="center">A self-hosted AI memory.<br>
Notes and agent knowledge in one place, a 3D knowledge graph, and an MCP server for Claude, Gemini and other agents.</p>

---

## What is Blossom?

Blossom stores your notes and the things your AI agents learn about you and your projects. Agents read and write over MCP (with OAuth); you browse and edit everything in a web app, on Android, and on the Mac. The server needs no LLM: structure comes from the agents, search and similarity come from local embeddings.

- **Notes and agent knowledge**: Markdown notes in folders, plus short agent-written facts, kept separate. Agent writes are versioned (revisions, audit log, soft delete, optimistic locking).
- **3D graph**: you in the center, topics as clouds around you, entities and links as stars. Topics are derived from the entities your agents attach to entries.
- **MCP for agents**: Claude, Gemini CLI and any MCP client can recall, search, write and link. Imported content is flagged as data to guard against prompt injection.
- **Code graphs**: give the server a repository URL and it imports and indexes the code graph itself (needs Graphify in the image, see below). Agents can then explain, search and trace paths through code.
- **Browser setup**: the first start prints a one-time setup URL. The wizard creates a local admin (email and password) or connects Google sign-in.
- **Encrypted backup to Google Drive**: restic and rclone are built in, configured in the browser under Settings → Backup, runs daily.
- **Import**: Obsidian or Markdown ZIP, another Blossom server (URL and API token), or a backup snapshot. Imports are previewed first and can be repeated without creating duplicates ([ADR 0022](docs/adr/0022-import-aus-mehreren-quellen.md)).
- **Apps**: Android app (native notes and editor, graph via the web app), macOS app (SwiftUI), iOS app in preparation.
- **Privacy**: every server serves a public policy at `/privacy`.
- **Efficient**: one Rust binary, SQLite, no database server. Target on a Raspberry Pi 5: under 50 MB RAM idle, near-zero idle CPU, start in under a second. The embedding model loads lazily and unloads after 10 minutes idle.

## Quickstart (Docker)

```bash
docker run -d --name blossom -p 127.0.0.1:8081:8081 -v blossom-data:/data ghcr.io/jakobneri/blossom:latest
docker logs blossom | grep "setup required"    # setup URL and one-time token
```

Open `http://127.0.0.1:8081/setup`, enter the token and create the first admin. All data lives in the `blossom-data` volume. Runs on x86_64 and aarch64.

Put a reverse proxy with HTTPS (see [`deploy/Caddyfile.example`](deploy/Caddyfile.example)) or a Cloudflare Tunnel in front for access from outside, and set the public URL accordingly. More options (Compose, setup script, backup, code graphs, updates): [deploy/docker/README.md](deploy/docker/README.md). Without Docker, a systemd unit is available: [deploy/README.md](deploy/README.md).

> The repository is public, but the image on ghcr.io is still private: pulling it needs `docker login ghcr.io` with a token that has `read:packages`.

Images are tagged `v<server version>` (from `Cargo.toml`, also shown by `/health`) and `latest`.

## Apps

- **Android**: APKs are published as GitHub releases tagged `android-v*`. Android and server versions are independent.
- **macOS**: [macos/](macos), builds without Xcode.
- **iOS**: in preparation, see [ios/README.md](ios/README.md).

## Business and teams

Team workspaces with members and roles work, and the web app has a workspace switcher and a team page. The rest of [docs/business-spec.md](docs/business-spec.md) ([ADR 0021](docs/adr/0021-business-workspaces.md)) is still open.

## Architecture

- **`blossomd`**: one Rust binary (tokio, axum) with REST API, MCP server, OAuth 2.1 server, workers and embedded web assets.
- **Storage**: SQLite (WAL) with FTS5 and `sqlite-vec`.
- **Web**: React, TypeScript, Vite, three.js. Built statically; Node is only needed at build time.
- **Android**: Kotlin, Jetpack Compose, online-first with an offline outbox for new notes.

The full specification is in [docs/spec.md](docs/spec.md); design decisions are in [docs/adr/](docs/adr).

## Repository

| Folder | Contents |
|---|---|
| [`crates/`](crates) | Rust workspace (`blossomd` and library crates) |
| [`web/`](web) | Web app |
| [`android/`](android) | Android app |
| [`macos/`](macos) | macOS app |
| [`ios/`](ios) | iOS app |
| [`deploy/`](deploy) | Docker, systemd, tunnel and backup setup |
| [`docs/`](docs) | Spec, ADRs, plans |
| [`brand/`](brand) | Logo variants and generator |

## Development

```bash
cargo run -p blossomd                # backend
cd web && npm ci && npm run dev      # web app, proxies /api, /oauth, /.well-known to 127.0.0.1:8081
```

Checks before a PR: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `npm run build && npm run lint` in `web/`. Contributor notes are in [CLAUDE.md](CLAUDE.md).

## License

Blossom is source-available under the [Functional Source License, Version 1.1, MIT Future License](LICENSE.md) (FSL-1.1-MIT). You may read, self-host, modify and use it for any purpose except offering a competing product or hosted service. Each version converts to the MIT license two years after its release.
