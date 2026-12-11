//! Import von einem anderen Blossom-Server über dessen REST-API (ADR 0022).
//!
//! Nur lesend, mit einem API-Token des anderen Servers. Der Token lebt nur im Speicher
//! und wird nie gespeichert. Notizen werden erst geladen, wenn sie sich geändert haben.

use std::{collections::HashMap, sync::Arc, time::Duration};

use blossom_domain::{EntityRef, Knowledge};
use serde::Deserialize;
use serde_json::Value;

use crate::source::{ImportSource, SourceError, SourceKnowledge, SourceNote};

const PAGE: usize = 1000;
const MAX_PAGES: usize = 200;
const MAX_RESPONSE: u64 = 64 * 1024 * 1024;

/// HTTP-Client für ausgehende Aufrufe. TLS mit rustls + ring (baut ohne cmake).
fn http_agent(timeout: Duration) -> ureq::Agent {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .new_agent()
}

pub struct RemoteBlossom {
    base: String,
    host: String,
    token: String,
    agent: ureq::Agent,
    /// Erwähnte Entitäten je Notiz/Wissen (aus dem Graph des anderen Servers).
    mentions: HashMap<String, Vec<EntityRef>>,
}

#[derive(Deserialize)]
struct RemoteNoteSummary {
    id: String,
    path: String,
    title: String,
    #[serde(default)]
    tags: Vec<String>,
    version: i64,
    updated_at: i64,
}

#[derive(Deserialize)]
struct RemoteGraph {
    #[serde(default)]
    nodes: Vec<RemoteNode>,
    #[serde(default)]
    edges: Vec<RemoteEdge>,
}

#[derive(Deserialize)]
struct RemoteNode {
    id: String,
    kind: String,
    label: String,
    detail: Option<String>,
}

#[derive(Deserialize)]
struct RemoteEdge {
    src: String,
    dst: String,
    relation: String,
}

impl RemoteBlossom {
    /// Prüft URL und Token mit einem ersten Aufruf und lädt die Entitäten-Zuordnung.
    pub fn connect(url: &str, token: &str) -> Result<Self, SourceError> {
        let url = url.trim().trim_end_matches('/');
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .ok_or_else(|| SourceError("URL must start with http:// or https://".into()))?;
        let host = rest.split('/').next().unwrap_or_default();
        if host.is_empty() || host.contains('@') || host.contains(char::is_whitespace) {
            return Err(SourceError("invalid server URL".into()));
        }
        let token = token.trim();
        if token.is_empty() {
            return Err(SourceError("token is required".into()));
        }
        let mut remote = Self {
            base: url.to_owned(),
            host: host.to_owned(),
            token: token.to_owned(),
            agent: http_agent(Duration::from_secs(60)),
            mentions: HashMap::new(),
        };
        remote.mentions = remote.load_mentions()?;
        Ok(remote)
    }

    fn get(&self, path: &str) -> Result<Value, SourceError> {
        let mut res = self
            .agent
            .get(&format!("{}/api/v1{path}", self.base))
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Accept", "application/json")
            .call()
            .map_err(|e| SourceError(format!("cannot reach server: {e}")))?;
        let status = res.status();
        if status == 401 || status == 403 {
            return Err(SourceError(
                "server rejected the token (needs notes:read and knowledge:read)".into(),
            ));
        }
        if !status.is_success() {
            return Err(SourceError(format!("server answered {status} for {path}")));
        }
        res.body_mut()
            .with_config()
            .limit(MAX_RESPONSE)
            .read_json::<Value>()
            .map_err(|e| SourceError(format!("unexpected answer for {path}: {e}")))
    }

    fn paged<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<Vec<T>, SourceError> {
        let mut out = Vec::new();
        for page in 0..MAX_PAGES {
            let json = self.get(&format!("{path}?limit={PAGE}&offset={}", page * PAGE))?;
            let items: Vec<T> = serde_json::from_value(json)
                .map_err(|e| SourceError(format!("unexpected answer for {path}: {e}")))?;
            let n = items.len();
            out.extend(items);
            if n < PAGE {
                break;
            }
        }
        Ok(out)
    }

    fn load_mentions(&self) -> Result<HashMap<String, Vec<EntityRef>>, SourceError> {
        let json = self.get("/graph?layers=notes,knowledge,entities&limit=5000")?;
        let graph: RemoteGraph = serde_json::from_value(json)
            .map_err(|e| SourceError(format!("unexpected graph answer: {e}")))?;
        let entities: HashMap<&str, &RemoteNode> = graph
            .nodes
            .iter()
            .filter(|n| n.kind == "entity")
            .map(|n| (n.id.as_str(), n))
            .collect();
        let mut out: HashMap<String, Vec<EntityRef>> = HashMap::new();
        for e in graph.edges.iter().filter(|e| e.relation == "mentions") {
            if let Some(n) = entities.get(e.dst.as_str()) {
                out.entry(e.src.clone()).or_default().push(EntityRef {
                    name: n.label.clone(),
                    entity_type: n.detail.clone(),
                });
            }
        }
        Ok(out)
    }
}

impl ImportSource for RemoteBlossom {
    fn kind(&self) -> String {
        format!("blossom:{}", self.host)
    }

    fn notes(&self) -> Result<Vec<SourceNote>, SourceError> {
        let items: Vec<RemoteNoteSummary> = self.paged("/notes")?;
        Ok(items
            .into_iter()
            .map(|n| SourceNote {
                entities: self.mentions.get(&n.id).cloned().unwrap_or_default(),
                hash: format!("v{}:{}", n.version, n.updated_at),
                key: n.id,
                path: n.path,
                title: n.title,
                tags: n.tags,
                body: None,
                preferred_id: None,
            })
            .collect())
    }

    fn load_body(&self, note: &SourceNote) -> Result<String, SourceError> {
        let json = self.get(&format!("/notes/{}", note.key))?;
        json.get("body_md")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| SourceError("note without body_md".into()))
    }

    fn knowledge(&self) -> Result<Vec<SourceKnowledge>, SourceError> {
        let items: Vec<Knowledge> = self.paged("/knowledge")?;
        Ok(items
            .into_iter()
            .map(|k| {
                let id = k.id.to_string();
                SourceKnowledge {
                    entities: self.mentions.get(&id).cloned().unwrap_or_default(),
                    hash: format!("v{}:{}", k.version, k.updated_at),
                    key: id,
                    content: k.content,
                    kind: k.kind,
                    scope: k.scope,
                    confidence: k.confidence,
                    source_ref: k.source_ref,
                    valid_from: k.valid_from,
                    valid_to: k.valid_to,
                    preferred_id: None,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    use super::*;

    /// Minimaler HTTP-Server mit festen Antworten je Pfad-Präfix.
    fn serve(routes: Vec<(&'static str, String)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { break };
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = req.lines().next().unwrap_or_default().to_owned();
                let authed = req.contains("Bearer secret");
                let (status, body) = if !authed {
                    ("401 Unauthorized", "{}".to_owned())
                } else {
                    routes
                        .iter()
                        .find(|(p, _)| line.contains(p))
                        .map_or(("404 Not Found", "{}".to_owned()), |(_, b)| {
                            ("200 OK", b.clone())
                        })
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn reads_notes_knowledge_and_entities() {
        let note = "11111111-1111-7111-8111-111111111111";
        let know = "22222222-2222-7222-8222-222222222222";
        let ent = "33333333-3333-7333-8333-333333333333";
        let base = serve(vec![
            (
                "/api/v1/graph",
                format!(
                    r#"{{"nodes":[{{"id":"{ent}","kind":"entity","label":"Pi 5","detail":"device"}}],
                        "edges":[{{"src":"{note}","dst":"{ent}","relation":"mentions"}},
                                 {{"src":"{know}","dst":"{ent}","relation":"mentions"}}]}}"#
                ),
            ),
            (
                "/api/v1/notes/11111111",
                r##"{"body_md":"# Hallo"}"##.to_owned(),
            ),
            (
                "/api/v1/notes?",
                format!(
                    r#"[{{"id":"{note}","path":"A/B.md","title":"B","tags":["x"],"version":3,"updated_at":42}}]"#
                ),
            ),
            (
                "/api/v1/knowledge?",
                format!(
                    r#"[{{"id":"{know}","content":"Fakt","kind":"fact","scope":null,"confidence":null,
                         "source_ref":null,"created_by":null,"created_at":1,"updated_at":2,
                         "valid_from":null,"valid_to":null,"deleted_at":null,"version":1}}]"#
                ),
            ),
        ]);
        let remote = RemoteBlossom::connect(&base, "secret").unwrap();
        let notes = remote.notes().unwrap();
        assert_eq!(notes[0].hash, "v3:42");
        assert_eq!(notes[0].entities[0].name, "Pi 5");
        assert_eq!(remote.load_body(&notes[0]).unwrap(), "# Hallo");
        let k = remote.knowledge().unwrap();
        assert_eq!(k[0].content, "Fakt");
        assert_eq!(k[0].entities.len(), 1);
        assert!(remote.kind().starts_with("blossom:127.0.0.1"));
    }

    #[test]
    fn rejects_bad_url_token_and_wrong_credentials() {
        assert!(RemoteBlossom::connect("ftp://x", "t").is_err());
        assert!(RemoteBlossom::connect("https://", "t").is_err());
        assert!(RemoteBlossom::connect("https://a@b", "t").is_err());
        assert!(RemoteBlossom::connect("https://x", " ").is_err());
        let base = serve(vec![]);
        let e = RemoteBlossom::connect(&base, "wrong").err().unwrap();
        assert!(e.0.contains("token"));
    }
}
