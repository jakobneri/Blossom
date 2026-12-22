//! Parser für Graphify-Code-Graphen im NetworkX-Node-Link-Format (ADR 0010).

use std::collections::HashMap;

use blossom_domain::{CodeConfidence, CodeEdge, CodeNode};
use serde_json::Value;

pub const MAX_CODE_NODES: usize = 30_000;
pub const MAX_CODE_EDGES: usize = 100_000;
pub const MAX_LABEL_LEN: usize = 200;
const MAX_KEY_LEN: usize = 512;
const MAX_KIND_LEN: usize = 64;
const MAX_PATH_LEN: usize = 500;
const MAX_LOC_LEN: usize = 100;
const MAX_SIGNATURE_LEN: usize = 300;
const MAX_DOC_LEN: usize = 200;
const MAX_REL_LEN: usize = 64;
const MAX_META_LEN: usize = 100;
const SUPPORTED_SCHEMA_VERSION: u64 = 1;

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error("invalid JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error("code graph root must be a JSON object")]
    ExpectedObject,
    #[error("missing schema_version (expected {SUPPORTED_SCHEMA_VERSION})")]
    MissingSchemaVersion,
    #[error("unsupported schema_version {0} (expected {SUPPORTED_SCHEMA_VERSION})")]
    UnsupportedSchemaVersion(String),
    #[error("missing or invalid '{0}' array")]
    InvalidArray(&'static str),
    #[error("too many nodes: {count} (max {max})")]
    TooManyNodes { count: usize, max: usize },
    #[error("too many edges: {count} (max {max})")]
    TooManyEdges { count: usize, max: usize },
    #[error("node at index {index} must be an object")]
    NodeNotObject { index: usize },
    #[error("node at index {index} has missing or invalid id")]
    InvalidNodeId { index: usize },
    #[error("edge at index {index} must be an object")]
    EdgeNotObject { index: usize },
    #[error("edge at index {index} has missing or invalid endpoint '{field}'")]
    InvalidEdgeEndpoint { index: usize, field: &'static str },
    #[error("edge at index {index} has invalid confidence '{value}'")]
    InvalidConfidence { index: usize, value: String },
}

/// Ergebnis des deterministischen Graphify-JSON-Parsings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCodeGraph {
    pub built_at_commit: Option<String>,
    pub graphify_version: Option<String>,
    pub nodes: Vec<CodeNode>,
    pub edges: Vec<CodeEdge>,
}

/// Parst eine Graphify-`graph.json` (Node-Link-Format, `schema_version = 1`).
pub fn parse_code_graph(bytes: &[u8]) -> Result<ParsedCodeGraph, IngestError> {
    let root: Value = serde_json::from_slice(bytes)?;
    let obj = root.as_object().ok_or(IngestError::ExpectedObject)?;

    check_schema_version(obj)?;

    let graph_meta = obj.get("graph").and_then(Value::as_object);
    let built_at_commit = extract_meta(obj, graph_meta, "built_at_commit");
    let graphify_version = extract_meta(obj, graph_meta, "graphify_version");

    let raw_nodes = obj
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or(IngestError::InvalidArray("nodes"))?;
    if raw_nodes.len() > MAX_CODE_NODES {
        return Err(IngestError::TooManyNodes {
            count: raw_nodes.len(),
            max: MAX_CODE_NODES,
        });
    }

    let raw_edges = match (obj.get("links"), obj.get("edges")) {
        (Some(v), _) => v
            .as_array()
            .ok_or(IngestError::InvalidArray("links"))?
            .as_slice(),
        (None, Some(v)) => v
            .as_array()
            .ok_or(IngestError::InvalidArray("edges"))?
            .as_slice(),
        (None, None) => &[],
    };
    if raw_edges.len() > MAX_CODE_EDGES {
        return Err(IngestError::TooManyEdges {
            count: raw_edges.len(),
            max: MAX_CODE_EDGES,
        });
    }

    let mut nodes: Vec<CodeNode> = Vec::with_capacity(raw_nodes.len());
    let mut seen: HashMap<String, usize> = HashMap::with_capacity(raw_nodes.len());
    for (index, item) in raw_nodes.iter().enumerate() {
        let node_obj = item
            .as_object()
            .ok_or(IngestError::NodeNotObject { index })?;
        let key = parse_id(node_obj.get("id")).ok_or(IngestError::InvalidNodeId { index })?;
        let label = sanitize_opt(node_obj.get("label"), MAX_LABEL_LEN)
            .unwrap_or_else(|| truncate(&key, MAX_LABEL_LEN));
        let kind = sanitize_opt(node_obj.get("file_type"), MAX_KIND_LEN)
            .or_else(|| sanitize_opt(node_obj.get("kind"), MAX_KIND_LEN))
            .or_else(|| sanitize_opt(node_obj.get("type"), MAX_KIND_LEN))
            .unwrap_or_else(|| "unknown".to_owned());
        let source_file = sanitize_opt(node_obj.get("source_file"), MAX_PATH_LEN);
        let source_location = parse_location(node_obj.get("source_location"));
        let community = node_obj.get("community").and_then(Value::as_i64);
        let signature = sanitize_opt(node_obj.get("signature"), MAX_SIGNATURE_LEN);
        let doc = first_line_opt(
            node_obj.get("doc").or_else(|| node_obj.get("docstring")),
            MAX_DOC_LEN,
        );

        let node = CodeNode {
            key: key.clone(),
            label,
            kind,
            source_file,
            source_location,
            community,
            signature,
            doc,
        };
        if let Some(&pos) = seen.get(&key) {
            nodes[pos] = node;
        } else {
            seen.insert(key, nodes.len());
            nodes.push(node);
        }
    }

    let mut edges = Vec::with_capacity(raw_edges.len());
    for (index, item) in raw_edges.iter().enumerate() {
        let edge_obj = item
            .as_object()
            .ok_or(IngestError::EdgeNotObject { index })?;
        let (src_key, dst_key) = parse_edge_endpoints(edge_obj, index)?;
        let relation = sanitize_opt(edge_obj.get("relation"), MAX_REL_LEN)
            .unwrap_or_else(|| "related_to".to_owned());
        let confidence = match edge_obj.get("confidence") {
            None | Some(Value::Null) => CodeConfidence::Inferred,
            Some(Value::String(s)) => {
                CodeConfidence::parse(s).ok_or_else(|| IngestError::InvalidConfidence {
                    index,
                    value: s.clone(),
                })?
            }
            Some(other) => {
                return Err(IngestError::InvalidConfidence {
                    index,
                    value: other.to_string(),
                });
            }
        };
        edges.push(CodeEdge {
            src_key,
            dst_key,
            relation,
            confidence,
        });
    }

    Ok(ParsedCodeGraph {
        built_at_commit,
        graphify_version,
        nodes,
        edges,
    })
}

fn check_schema_version(obj: &serde_json::Map<String, Value>) -> Result<(), IngestError> {
    let raw = obj
        .get("schema_version")
        .or_else(|| {
            obj.get("graph")
                .and_then(Value::as_object)
                .and_then(|g| g.get("schema_version"))
        })
        .ok_or(IngestError::MissingSchemaVersion)?;
    match raw.as_u64() {
        Some(SUPPORTED_SCHEMA_VERSION) => Ok(()),
        Some(other) => Err(IngestError::UnsupportedSchemaVersion(other.to_string())),
        None => Err(IngestError::UnsupportedSchemaVersion(raw.to_string())),
    }
}

fn extract_meta(
    obj: &serde_json::Map<String, Value>,
    graph_meta: Option<&serde_json::Map<String, Value>>,
    key: &str,
) -> Option<String> {
    sanitize_opt(obj.get(key), MAX_META_LEN)
        .or_else(|| graph_meta.and_then(|g| sanitize_opt(g.get(key), MAX_META_LEN)))
}

fn parse_edge_endpoints(
    edge_obj: &serde_json::Map<String, Value>,
    index: usize,
) -> Result<(String, String), IngestError> {
    let has_internal = edge_obj.contains_key("_src") || edge_obj.contains_key("_tgt");
    if has_internal {
        let src = parse_id(edge_obj.get("_src")).ok_or(IngestError::InvalidEdgeEndpoint {
            index,
            field: "_src",
        })?;
        let dst = parse_id(edge_obj.get("_tgt")).ok_or(IngestError::InvalidEdgeEndpoint {
            index,
            field: "_tgt",
        })?;
        Ok((src, dst))
    } else {
        let src = parse_id(edge_obj.get("source")).ok_or(IngestError::InvalidEdgeEndpoint {
            index,
            field: "source",
        })?;
        let dst = parse_id(edge_obj.get("target")).ok_or(IngestError::InvalidEdgeEndpoint {
            index,
            field: "target",
        })?;
        Ok((src, dst))
    }
}

fn parse_id(v: Option<&Value>) -> Option<String> {
    let raw = match v? {
        Value::String(s) => s.clone(),
        Value::Number(n) if n.is_i64() || n.is_u64() => n.to_string(),
        _ => return None,
    };
    let clean = strip_control(&raw);
    let trimmed = clean.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_KEY_LEN {
        return None;
    }
    Some(trimmed.to_owned())
}

fn parse_location(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Number(n) if n.is_i64() || n.is_u64() => Some(format!("L{n}")),
        other => sanitize_opt(Some(other), MAX_LOC_LEN),
    }
}

fn sanitize_opt(v: Option<&Value>, max_chars: usize) -> Option<String> {
    let s = v?.as_str()?;
    let clean = strip_control(s);
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(truncate(trimmed, max_chars))
}

/// Erste nicht leere Zeile eines Texts (für die Doku), ohne Steuerzeichen.
fn first_line_opt(v: Option<&Value>, max_chars: usize) -> Option<String> {
    let line = v?
        .as_str()?
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?;
    sanitize_opt(Some(&Value::from(line)), max_chars)
}

fn strip_control(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_owned()
    } else {
        s.chars().take(max_chars).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_links_format_and_metadata() {
        let json = br#"{
            "schema_version": 1,
            "built_at_commit": "abc1234",
            "graphify_version": "0.3.2",
            "nodes": [
                {
                    "id": "src/main.rs::main",
                    "label": "main\n()\u0007",
                    "file_type": "code",
                    "source_file": "src/main.rs",
                    "source_location": "L1-L20",
                    "community": 2
                },
                {
                    "id": "README.md",
                    "label": "README",
                    "file_type": "doc",
                    "source_file": "README.md",
                    "community": 2
                }
            ],
            "links": [
                {
                    "source": "README.md",
                    "target": "src/main.rs::main",
                    "relation": "references",
                    "confidence": "INFERRED"
                }
            ]
        }"#;

        let parsed = parse_code_graph(json).unwrap();
        assert_eq!(parsed.built_at_commit.as_deref(), Some("abc1234"));
        assert_eq!(parsed.graphify_version.as_deref(), Some("0.3.2"));
        assert_eq!(parsed.nodes.len(), 2);
        assert_eq!(parsed.nodes[0].label, "main()");
        assert_eq!(parsed.nodes[0].kind, "code");
        assert_eq!(parsed.nodes[0].source_file.as_deref(), Some("src/main.rs"));
        assert_eq!(parsed.nodes[0].source_location.as_deref(), Some("L1-L20"));
        assert_eq!(parsed.nodes[0].community, Some(2));
        assert_eq!(parsed.edges.len(), 1);
        assert_eq!(parsed.edges[0].src_key, "README.md");
        assert_eq!(parsed.edges[0].dst_key, "src/main.rs::main");
        assert_eq!(parsed.edges[0].relation, "references");
        assert_eq!(parsed.edges[0].confidence, CodeConfidence::Inferred);
    }

    #[test]
    fn parses_edges_with_internal_direction() {
        let json = br#"{
            "schema_version": 1,
            "graph": {
                "built_at_commit": "deadbeef",
                "graphify_version": "0.4.0"
            },
            "nodes": [
                {"id": "a", "label": "A", "file_type": "code"},
                {"id": "b", "label": "B", "file_type": "code"}
            ],
            "edges": [
                {
                    "source": "b",
                    "target": "a",
                    "_src": "a",
                    "_tgt": "b",
                    "relation": "calls",
                    "confidence": "EXTRACTED"
                }
            ]
        }"#;

        let parsed = parse_code_graph(json).unwrap();
        assert_eq!(parsed.built_at_commit.as_deref(), Some("deadbeef"));
        assert_eq!(parsed.graphify_version.as_deref(), Some("0.4.0"));
        assert_eq!(parsed.edges[0].src_key, "a");
        assert_eq!(parsed.edges[0].dst_key, "b");
        assert_eq!(parsed.edges[0].confidence, CodeConfidence::Extracted);
    }

    #[test]
    fn rejects_wrong_or_missing_schema_version() {
        let wrong = br#"{"schema_version": 2, "nodes": [], "links": []}"#;
        let err = parse_code_graph(wrong).unwrap_err();
        assert!(matches!(err, IngestError::UnsupportedSchemaVersion(_)));

        let missing = br#"{"nodes": [], "links": []}"#;
        let err = parse_code_graph(missing).unwrap_err();
        assert!(matches!(err, IngestError::MissingSchemaVersion));
    }

    #[test]
    fn truncates_long_labels_and_rejects_excess_counts() {
        let long_label = "x".repeat(MAX_LABEL_LEN + 50);
        let json = format!(
            r#"{{"schema_version": 1, "nodes": [{{"id": "n1", "label": "{long_label}\u0000"}}], "links": []}}"#
        );
        let parsed = parse_code_graph(json.as_bytes()).unwrap();
        assert_eq!(parsed.nodes[0].label.chars().count(), MAX_LABEL_LEN);
        assert!(!parsed.nodes[0].label.contains('\0'));

        let too_many_nodes: Vec<serde_json::Value> = (0..=MAX_CODE_NODES)
            .map(|i| serde_json::json!({"id": format!("n{i}")}))
            .collect();
        let big = serde_json::json!({
            "schema_version": 1,
            "nodes": too_many_nodes,
            "links": []
        });
        let err = parse_code_graph(big.to_string().as_bytes()).unwrap_err();
        assert!(matches!(err, IngestError::TooManyNodes { .. }));

        let too_many_edges: Vec<serde_json::Value> = (0..=MAX_CODE_EDGES)
            .map(|_| serde_json::json!({"source": "a", "target": "b"}))
            .collect();
        let big_edges = serde_json::json!({
            "schema_version": 1,
            "nodes": [{"id": "a"}, {"id": "b"}],
            "edges": too_many_edges
        });
        let err = parse_code_graph(big_edges.to_string().as_bytes()).unwrap_err();
        assert!(matches!(err, IngestError::TooManyEdges { .. }));
    }
}
