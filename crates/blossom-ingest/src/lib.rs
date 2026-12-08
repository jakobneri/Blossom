//! Importer: Graphify code-graph JSON (und später Obsidian, Markdown, PDF, DOCX, Chat-Exports).

mod code_graph;

pub use code_graph::{
    IngestError, MAX_CODE_EDGES, MAX_CODE_NODES, MAX_LABEL_LEN, ParsedCodeGraph, parse_code_graph,
};
