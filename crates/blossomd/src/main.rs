//! `blossomd`: ein Prozess für API, MCP, OAuth, Worker und Web-Assets.
//! Gerüst; der Server (axum, tokio) entsteht in M0, siehe docs/spec.md §5 und §17.

fn main() {
    println!("blossomd {}", env!("CARGO_PKG_VERSION"));
}
