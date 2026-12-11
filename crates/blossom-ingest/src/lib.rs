//! Importer: Graphify code-graph JSON (und später Obsidian, Markdown, PDF, DOCX, Chat-Exports).

mod code_graph;
mod repo_import;
mod vault;

pub use code_graph::{
    IngestError, MAX_CODE_EDGES, MAX_CODE_NODES, MAX_LABEL_LEN, ParsedCodeGraph, parse_code_graph,
};
pub use repo_import::{RepoBuild, RepoImportError, RepoImporter, parse_repo};
pub use vault::{
    MAX_NOTE_BYTES, MAX_VAULT_NOTES, ParsedVault, VaultError, VaultNote, VaultSkipped,
    parse_vault_zip,
};
