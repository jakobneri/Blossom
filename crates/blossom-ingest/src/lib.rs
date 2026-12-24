//! Importer: Graphify code-graph JSON (und später Obsidian, Markdown, PDF, DOCX, Chat-Exports).

mod code_graph;
mod forward;
mod remote;
mod repo_import;
mod source;
mod vault;

pub use code_graph::{
    IngestError, MAX_CODE_EDGES, MAX_CODE_NODES, MAX_LABEL_LEN, ParsedCodeGraph, parse_code_graph,
};
pub use forward::{
    ForwardRequest, ForwardResponse, MAX_RESPONSE_BYTES, forward, is_public_ip, normalize_base_url,
    normalize_hook_url, post_json,
};
pub use remote::RemoteBlossom;
pub use repo_import::{RepoBuild, RepoImportError, RepoImporter, parse_repo};
pub use source::{ImportSource, Skipped, SourceError, SourceKnowledge, SourceNote, VaultSource};
pub use vault::{
    MAX_NOTE_BYTES, MAX_VAULT_NOTES, ParsedVault, SOURCE_KIND as VAULT_SOURCE_KIND, VaultError,
    VaultNote, VaultSkipped, parse_vault_zip,
};
