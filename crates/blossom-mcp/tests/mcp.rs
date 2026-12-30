use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use blossom_service::{
    ClientKind, Service, Store,
    domain::{Actor, EntityRef, NewNote, Scope, Source},
};
use serde_json::{Value, json};
use tower::ServiceExt;

struct T {
    svc: Arc<Service>,
    owner: blossom_service::domain::Id,
    router: Router,
    token: String,
    reader: String,
}

fn setup() -> T {
    let svc = Arc::new(Service::new(Store::open_in_memory().unwrap()));
    let owner = svc.ensure_owner("jakob@example.com").unwrap();
    svc.use_start_fields(owner).unwrap();
    let all = [
        Scope::NotesRead,
        Scope::NotesWrite,
        Scope::KnowledgeRead,
        Scope::KnowledgeWrite,
    ];
    let (_, token) = svc
        .create_api_token(owner, "agent", ClientKind::Agent, &all)
        .unwrap();
    let (_, reader) = svc
        .create_api_token(owner, "reader", ClientKind::Agent, &[Scope::KnowledgeRead])
        .unwrap();
    T {
        router: blossom_mcp::router(Arc::clone(&svc), &["blossom.example.com".into()]),
        svc,
        owner,
        token,
        reader,
    }
}

impl T {
    async fn rpc(&self, token: Option<&str>, host: &str, body: Value) -> (StatusCode, Value) {
        let mut req = Request::post("/mcp")
            .header(header::HOST, host)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream");
        if let Some(t) = token {
            req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        let res = self
            .router
            .clone()
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), 1 << 22).await.unwrap();
        let v = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
        (status, v)
    }

    async fn call(&self, token: &str, name: &str, args: Value) -> (bool, Value) {
        let (s, v) = self
            .rpc(
                Some(token),
                "localhost:8081",
                json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                       "params": {"name": name, "arguments": args}}),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let r = &v["result"];
        let text = r["content"][0]["text"].as_str().unwrap_or_default();
        let parsed = serde_json::from_str(text).unwrap_or(Value::String(text.into()));
        (r["isError"].as_bool().unwrap_or(false), parsed)
    }
}

fn init() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "test", "version": "1"}}})
}

#[tokio::test]
async fn requires_token_and_known_host() {
    let t = setup();
    let (s, _) = t.rpc(None, "localhost", init()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = t.rpc(Some("bls_nope"), "localhost", init()).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, v) = t.rpc(Some(&t.token), "blossom.example.com", init()).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["result"]["serverInfo"]["name"], "blossom");
    assert!(
        v["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("Agent-Wissen")
    );
    let (s, _) = t.rpc(Some(&t.token), "evil.example.net", init()).await;
    assert_ne!(s, StatusCode::OK);
}

#[tokio::test]
async fn tools_roundtrip() {
    let t = setup();
    let (s, v) = t
        .rpc(
            Some(&t.token),
            "localhost",
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let names: Vec<&str> = v["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for n in [
        "search",
        "get_note",
        "create_note",
        "update_note",
        "move_note",
        "delete_note",
        "list_folder",
        "add_knowledge",
        "update_knowledge",
        "forget_knowledge",
        "get_entity",
        "delete_entity",
        "cleanup_orphan_entities",
        "link",
        "recall",
        "shortest_path",
        "explain_node",
        "affected",
        "graph_insights",
        "get_settings",
        "update_settings",
        "list_fields",
        "list_unassigned",
    ] {
        assert!(names.contains(&n), "missing tool {n}");
    }

    let (err, fields) = t.call(&t.token, "list_fields", json!({})).await;
    assert!(!err, "{fields}");
    assert_eq!(fields["fields"].as_array().unwrap().len(), 5);
    assert!(fields["fields"][0].get("tones").is_none());

    let (err, note) = t
        .call(
            &t.token,
            "create_note",
            json!({"title": "Pi Setup", "body_md": "Cloudflare Tunnel auf Port 8161",
                   "path": "Ops/", "tags": ["pi"],
                   "entities": [{"name": "Raspberry Pi", "type": "device"}]}),
        )
        .await;
    assert!(!err, "{note}");
    assert_eq!(note["path"], "Ops/Pi Setup.md");
    let id = note["id"].as_str().unwrap().to_owned();

    let (_, k) = t
        .call(
            &t.token,
            "add_knowledge",
            json!({"content": "Jakob trinkt Kaffee schwarz.", "kind": "preference",
                   "entities": [{"name": "Jakob", "type": "person"}]}),
        )
        .await;
    assert_eq!(k["kind"], "preference");

    let (_, hits) = t.call(&t.token, "search", json!({"query": "tunnel"})).await;
    assert_eq!(hits[0]["id"], id.as_str());

    // recall: langer Kontext, kompakte Treffer aus Notizen und Wissen.
    let (err, items) = t
        .call(
            &t.token,
            "recall",
            json!({"context": "Wir richten gerade den Tunnel ein und Jakob will dabei Kaffee."}),
        )
        .await;
    assert!(!err, "{items}");
    let items = items.as_array().unwrap();
    let kinds: Vec<&str> = items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert!(
        kinds.contains(&"note") && kinds.contains(&"knowledge"),
        "{items:?}"
    );
    let k_item = items.iter().find(|i| i["kind"] == "knowledge").unwrap();
    assert_eq!(k_item["text"], "Jakob trinkt Kaffee schwarz.");
    let (_, n) = t
        .call(&t.token, "get_note", json!({"note": "Ops/Pi Setup.md"}))
        .await;
    assert_eq!(n["version"], 1);

    // Versionskonflikt kommt als Tool-Fehler mit Hinweis.
    let (err, msg) = t
        .call(
            &t.token,
            "update_note",
            json!({"id": id, "version": 7, "body_md": "x"}),
        )
        .await;
    assert!(err);
    assert!(msg.as_str().unwrap().contains("current version 1"));
    let (err, _) = t
        .call(
            &t.token,
            "move_note",
            json!({"id": id, "path": "Archiv/Pi.md", "version": 1}),
        )
        .await;
    assert!(!err);
    let (_, l) = t
        .call(&t.token, "list_folder", json!({"path": "Archiv"}))
        .await;
    assert_eq!(l["notes"][0]["title"], "Pi Setup");

    let (err, _) = t
        .call(
            &t.token,
            "link",
            json!({"src": "Jakob", "dst": "Raspberry Pi", "relation": "owns"}),
        )
        .await;
    assert!(!err);
    let (_, e) = t
        .call(&t.token, "get_entity", json!({"name_or_id": "jakob"}))
        .await;
    assert_eq!(e["knowledge"][0]["content"], "Jakob trinkt Kaffee schwarz.");
    assert_eq!(e["relations"][0]["node"]["label"], "Raspberry Pi");

    // Ohne Schreibrecht: Tool-Fehler, kein Protokollfehler.
    let (err, msg) = t
        .call(&t.reader, "add_knowledge", json!({"content": "x"}))
        .await;
    assert!(err);
    assert!(msg.as_str().unwrap().contains("knowledge:write"));
    let (err, _) = t.call(&t.token, "get_note", json!({"note": "nope"})).await;
    assert!(err);

    // Resources
    let (s, v) = t
        .rpc(
            Some(&t.token),
            "localhost",
            json!({"jsonrpc": "2.0", "id": 3, "method": "resources/read",
                   "params": {"uri": format!("blossom://note/{id}")}}),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        v["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("# Pi Setup")
    );
    let (_, v) = t
        .rpc(
            Some(&t.token),
            "localhost",
            json!({"jsonrpc": "2.0", "id": 4, "method": "resources/templates/list", "params": {}}),
        )
        .await;
    assert_eq!(
        v["result"]["resourceTemplates"].as_array().unwrap().len(),
        3
    );

    let (err, _) = t
        .call(&t.token, "forget_knowledge", json!({"id": k["id"]}))
        .await;
    assert!(!err);
    let (_, hits) = t.call(&t.token, "search", json!({"query": "kaffee"})).await;
    assert!(hits.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn graph_analysis_tools_roundtrip_and_mark_imports() {
    let t = setup();

    // Prüfe readOnlyHint bei allen vier Analyse-Tools.
    let (_, list) = t
        .rpc(
            Some(&t.token),
            "localhost",
            json!({"jsonrpc": "2.0", "id": 10, "method": "tools/list", "params": {}}),
        )
        .await;
    for tool_name in [
        "shortest_path",
        "explain_node",
        "affected",
        "graph_insights",
    ] {
        let tool = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["name"] == tool_name)
            .unwrap();
        assert_eq!(
            tool["annotations"]["readOnlyHint"], true,
            "{tool_name} must have readOnlyHint=true"
        );
    }

    // Importierte Notiz anlegen, um source="import" + notice-Markierung zu testen.
    let importer = Actor {
        owner_id: t.owner,
        client_id: None,
        source: Source::Import,
        scopes: vec![Scope::NotesRead, Scope::NotesWrite, Scope::KnowledgeWrite],
        rights: Default::default(),
    };
    let imported = t
        .svc
        .create_note(
            &importer,
            NewNote {
                title: "Importierte Quelle".into(),
                body_md: "Fremder Inhalt".into(),
                entities: vec![EntityRef {
                    name: "Blossom".into(),
                    entity_type: Some("project".into()),
                }],
                ..NewNote::default()
            },
        )
        .unwrap();

    let (err, _) = t
        .call(
            &t.token,
            "create_note",
            json!({
                "title": "Architektur",
                "body_md": "Verweist auf [[Importierte Quelle]]",
                "entities": [{"name": "Blossom", "type": "project"}]
            }),
        )
        .await;
    assert!(!err);
    let (err, _) = t
        .call(
            &t.token,
            "link",
            json!({"src": "Blossom", "dst": "Raspberry Pi", "relation": "runs_on"}),
        )
        .await;
    assert!(!err);
    let (err, _) = t
        .call(
            &t.token,
            "link",
            json!({"src": "Jakob", "dst": "Blossom", "relation": "builds"}),
        )
        .await;
    assert!(!err);

    // 1. explain_node (Auflösung per Name + mark_imports)
    let (err, exp) = t
        .call(&t.token, "explain_node", json!({"id_or_name": "Blossom"}))
        .await;
    assert!(!err, "{exp}");
    assert_eq!(exp["node"]["kind"], "entity");
    let imported_edge = exp["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["edges"].as_array().unwrap())
        .find(|e| e["node"]["id"] == imported.id.to_string())
        .unwrap();
    assert_eq!(imported_edge["node"]["source"], "import");
    assert!(imported_edge["node"]["notice"].as_str().is_some());

    // 2. shortest_path (Notiztitel -> Entität)
    let (err, path) = t
        .call(
            &t.token,
            "shortest_path",
            json!({"src": "Importierte Quelle", "dst": "Raspberry Pi", "max_depth": 4}),
        )
        .await;
    assert!(!err, "{path}");
    assert_eq!(path["found"], true);
    assert_eq!(path["hops"], 2);
    assert_eq!(path["src"]["source"], "import");
    assert!(path["src"]["notice"].as_str().is_some());
    assert_eq!(path["nodes"][0]["source"], "import");
    assert!(path["nodes"][0]["notice"].as_str().is_some());

    // 3. affected (über Notiztitel/Entität)
    let (err, aff) = t
        .call(
            &t.token,
            "affected",
            json!({"seed": "Architektur", "max_depth": 2}),
        )
        .await;
    assert!(!err, "{aff}");
    assert!(aff["total_affected"].as_u64().unwrap() >= 2);
    let layer1 = aff["layers"][0]["nodes"].as_array().unwrap();
    let imp_hit = layer1
        .iter()
        .find(|n| n["node"]["id"] == imported.id.to_string())
        .unwrap();
    assert!(imp_hit["node"]["notice"].as_str().is_some());

    // 4. graph_insights (ohne Besitzer-Entität "Jakob")
    let (err, ins) = t.call(&t.token, "graph_insights", json!({})).await;
    assert!(!err, "{ins}");
    let central = ins["central_nodes"].as_array().unwrap();
    assert!(!central.is_empty());
    assert!(central.iter().all(|c| c["node"]["label"] != "Jakob"));
}

fn import_sample_code_graph(t: &T) -> blossom_service::domain::CodeGraph {
    let admin = Actor {
        owner_id: t.owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    let payload = json!({
        "schema_version": 1,
        "built_at_commit": "cafebabe",
        "nodes": [
            {"id": "src/main.rs::main", "label": "main", "file_type": "function", "source_file": "src/main.rs", "source_location": "L1-L20", "community": 0},
            {"id": "src/service.rs::Service", "label": "Service", "file_type": "struct", "source_file": "src/service.rs", "source_location": "L10-L80", "community": 1},
            {"id": "src/store.rs::Store", "label": "Store", "file_type": "struct", "source_file": "src/store.rs", "source_location": "L5-L50", "community": 2},
            {"id": "src/hub.rs::Hub", "label": "Hub", "file_type": "struct", "source_file": "src/hub.rs", "community": 3},
            {"id": "src/a.rs::h1", "label": "helper_alpha", "file_type": "function", "source_file": "src/a.rs", "community": 3},
            {"id": "src/b.rs::h2", "label": "helper_beta", "file_type": "function", "source_file": "src/b.rs", "community": 3},
            {"id": "src/c.rs::h3", "label": "helper_gamma", "file_type": "function", "source_file": "src/c.rs", "community": 3},
            {"id": "src/d.rs::h4", "label": "helper_delta", "file_type": "function", "source_file": "src/d.rs", "community": 3},
            {"id": "src/e.rs::h5", "label": "helper_epsilon", "file_type": "function", "source_file": "src/e.rs", "community": 3},
            {"id": "src/f.rs::h6", "label": "helper_zeta", "file_type": "function", "source_file": "src/f.rs", "community": 3},
            {"id": "src/g.rs::h7", "label": "helper_eta", "file_type": "function", "source_file": "src/g.rs", "community": 3}
        ],
        "links": [
            {"source": "src/main.rs::main", "target": "src/service.rs::Service", "relation": "calls", "confidence": "EXTRACTED"},
            {"source": "src/service.rs::Service", "target": "src/store.rs::Store", "relation": "uses", "confidence": "INFERRED"},
            {"source": "src/main.rs::main", "target": "src/hub.rs::Hub", "relation": "calls", "confidence": "EXTRACTED"},
            {"source": "src/hub.rs::Hub", "target": "src/a.rs::h1", "relation": "calls", "confidence": "AMBIGUOUS"},
            {"source": "src/hub.rs::Hub", "target": "src/b.rs::h2", "relation": "calls", "confidence": "AMBIGUOUS"},
            {"source": "src/hub.rs::Hub", "target": "src/c.rs::h3", "relation": "calls", "confidence": "AMBIGUOUS"},
            {"source": "src/hub.rs::Hub", "target": "src/d.rs::h4", "relation": "calls", "confidence": "AMBIGUOUS"},
            {"source": "src/hub.rs::Hub", "target": "src/e.rs::h5", "relation": "calls", "confidence": "AMBIGUOUS"},
            {"source": "src/hub.rs::Hub", "target": "src/f.rs::h6", "relation": "calls", "confidence": "AMBIGUOUS"},
            {"source": "src/hub.rs::Hub", "target": "src/g.rs::h7", "relation": "calls", "confidence": "AMBIGUOUS"}
        ]
    });
    t.svc
        .import_code_graph(
            &admin,
            blossom_service::ImportCodeGraph {
                name: "Blossom",
                repo_url: Some("https://github.com/jakobneri/Blossom"),
                project: None,
                built_at_commit: None,
                json: payload.to_string().as_bytes(),
            },
        )
        .unwrap()
}

#[tokio::test]
async fn mcp_list_code_graphs() {
    let t = setup();
    let cg = import_sample_code_graph(&t);

    let (err, list) = t.call(&t.token, "list_code_graphs", json!({})).await;
    assert!(!err, "{list}");
    let items = list.as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], cg.id.to_string());
    assert_eq!(items[0]["name"], "Blossom");
    assert_eq!(items[0]["built_at_commit"], "cafebabe");

    // Ohne notes:read -> Tool-Fehler.
    let (err, msg) = t.call(&t.reader, "list_code_graphs", json!({})).await;
    assert!(err);
    assert!(msg.as_str().unwrap().contains("notes:read"));
}

#[tokio::test]
async fn mcp_code_explain() {
    let t = setup();
    import_sample_code_graph(&t);

    let (err, exp) = t
        .call(
            &t.token,
            "code_explain",
            json!({"graph": "Blossom", "symbol": "Service"}),
        )
        .await;
    assert!(!err, "{exp}");
    assert_eq!(exp["graph"]["name"], "Blossom");
    assert_eq!(exp["symbol"]["id"], "src/service.rs::Service");
    assert_eq!(exp["symbol"]["source"], "import");
    assert!(exp["symbol"]["notice"].as_str().is_some());
    assert_eq!(exp["total_edges"], 2);
    assert_eq!(exp["groups"][0]["confidence"], "EXTRACTED");
    assert!(
        exp["groups"][0]["edges"][0]["symbol"]["notice"]
            .as_str()
            .is_some()
    );

    // Mehrdeutiger Präfix "helper_" liefert bis zu 5 Kandidaten.
    let (err, msg) = t
        .call(
            &t.token,
            "code_explain",
            json!({"graph": "Blossom", "symbol": "helper_"}),
        )
        .await;
    assert!(err);
    let text = msg.as_str().unwrap();
    assert!(text.contains("ambiguous"), "{text}");
    assert!(text.contains("top 5"), "{text}");
}

#[tokio::test]
async fn mcp_code_path() {
    let t = setup();
    let cg = import_sample_code_graph(&t);

    let (err, path) = t
        .call(
            &t.token,
            "code_path",
            json!({"graph": cg.id.to_string(), "src": "main", "dst": "Store", "max_depth": 4}),
        )
        .await;
    assert!(!err, "{path}");
    assert_eq!(path["found"], true);
    assert_eq!(path["hops"], 2);
    assert_eq!(path["weakest_confidence"], "INFERRED");
    assert_eq!(path["src"]["source"], "import");
    assert!(path["src"]["notice"].as_str().is_some());
    assert_eq!(path["steps"][0]["confidence"], "EXTRACTED");
    assert_eq!(path["steps"][1]["confidence"], "INFERRED");
}

#[tokio::test]
async fn mcp_code_affected() {
    let t = setup();
    import_sample_code_graph(&t);

    let (err, aff) = t
        .call(
            &t.token,
            "code_affected",
            json!({"graph": "Blossom", "symbol": "main", "max_depth": 3}),
        )
        .await;
    assert!(!err, "{aff}");
    assert_eq!(aff["seed"]["id"], "src/main.rs::main");
    assert!(aff["seed"]["notice"].as_str().is_some());
    // Hub (> 6 Kanten) wird in Tiefe 1 gelistet mit damped=true, aber seine 7 helper_* werden nicht expandiert.
    let layer1 = aff["layers"][0]["symbols"].as_array().unwrap();
    let hub = layer1
        .iter()
        .find(|s| s["symbol"]["label"] == "Hub")
        .expect("Hub in layer 1");
    assert_eq!(hub["damped"], true);
    assert_eq!(aff["total_affected"], 3); // Service, Hub in Tiefe 1 + Store in Tiefe 2
}

#[tokio::test]
async fn mcp_settings() {
    let t = setup();
    let (err, s) = t
        .call(&t.token, "get_settings", json!({"schema": true}))
        .await;
    assert!(!err, "{s}");
    assert_eq!(s["settings"]["version"], 0);
    assert_eq!(s["settings"]["values"]["graph"]["physics"]["gravity"], 0.06);
    assert!(
        s["schema"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["key"] == "graph.physics.elasticity")
    );

    let (err, s) = t
        .call(
            &t.token,
            "update_settings",
            json!({"version": 0, "set": {"graph.physics.gravity": 0.2, "graph.colors.muted": "#123456"}}),
        )
        .await;
    assert!(!err, "{s}");
    assert_eq!(s["version"], 1);
    assert_eq!(s["values"]["graph"]["physics"]["gravity"], 0.2);
    assert!(s["toml"].as_str().unwrap().contains("gravity = 0.2"));

    // Außerhalb der Grenzen → Tool-Fehler, nichts geändert.
    let (err, msg) = t
        .call(
            &t.token,
            "update_settings",
            json!({"set": {"graph.physics.gravity": 9}}),
        )
        .await;
    assert!(err, "{msg}");
    assert!(msg.as_str().unwrap().contains("graph.physics.gravity"));

    // Veraltete Version → Konflikt.
    let (err, _) = t
        .call(
            &t.token,
            "update_settings",
            json!({"version": 0, "reset": ["*"]}),
        )
        .await;
    assert!(err);

    // Lesen ohne notes:read → Fehler.
    let (err, _) = t.call(&t.reader, "get_settings", json!({})).await;
    assert!(err);
}

#[tokio::test]
async fn mcp_validity_supersedes_and_related() {
    let t = setup();

    // Tool-Beschreibungen prüfen: supersedes mit Beispiel und valid_to ohne Löschen.
    let (_, list) = t
        .rpc(
            Some(&t.token),
            "localhost",
            json!({"jsonrpc": "2.0", "id": 20, "method": "tools/list", "params": {}}),
        )
        .await;
    let tools = list["result"]["tools"].as_array().unwrap();
    let add_desc = tools.iter().find(|x| x["name"] == "add_knowledge").unwrap()["description"]
        .as_str()
        .unwrap();
    assert!(add_desc.contains("supersedes"), "{add_desc}");
    let upd_desc = tools
        .iter()
        .find(|x| x["name"] == "update_knowledge")
        .unwrap()["description"]
        .as_str()
        .unwrap();
    assert!(upd_desc.contains("valid_to"), "{upd_desc}");

    let (err, old) = t
        .call(
            &t.token,
            "add_knowledge",
            json!({
                "content": "Blossom nutzt Port 8080 im Heimnetz.",
                "entities": [{"name": "Blossom"}]
            }),
        )
        .await;
    assert!(!err, "{old}");
    let old_id = old["id"].as_str().unwrap().to_owned();

    // Verwandter Fakt liefert related + hint.
    let (err, rel) = t
        .call(
            &t.token,
            "add_knowledge",
            json!({
                "content": "Blossom nutzt Port 9090 im Heimnetz.",
                "entities": [{"name": "Blossom"}]
            }),
        )
        .await;
    assert!(!err, "{rel}");
    assert_eq!(rel["related"][0]["id"], old_id);
    assert!(rel["hint"].as_str().unwrap().contains("supersedes"));

    // Ablösung per supersedes.
    let (err, sup) = t
        .call(
            &t.token,
            "add_knowledge",
            json!({
                "content": "Blossom läuft jetzt auf Port 8161.",
                "entities": [{"name": "Blossom"}],
                "supersedes": old_id
            }),
        )
        .await;
    assert!(!err, "{sup}");

    // search ohne include_expired findet 8080 nicht, mit include_expired: true schon.
    let (_, hits) = t.call(&t.token, "search", json!({"query": "8080"})).await;
    assert!(hits.as_array().unwrap().is_empty());

    let (_, hits_all) = t
        .call(
            &t.token,
            "search",
            json!({"query": "8080", "include_expired": true}),
        )
        .await;
    assert_eq!(hits_all[0]["id"], old_id);
    assert_eq!(hits_all[0]["expired"], true);

    // update_knowledge kann valid_to setzen, um einen Fakt zeitlich zu beenden.
    let past = blossom_service::domain::now() - 1000;
    let (err, ended) = t
        .call(
            &t.token,
            "update_knowledge",
            json!({"id": rel["id"], "valid_to": past}),
        )
        .await;
    assert!(!err, "{ended}");
    assert_eq!(ended["valid_to"], past);

    // recall liefert nur noch den gültigen Fakt.
    let (err, recalled) = t
        .call(
            &t.token,
            "recall",
            json!({"context": "Welchen Port nutzt Blossom im Heimnetz?"}),
        )
        .await;
    assert!(!err, "{recalled}");
    let recalled = recalled.as_array().unwrap();
    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0]["id"], sup["id"]);
}

#[tokio::test]
async fn delete_entity_and_cleanup_orphans() {
    let t = setup();
    let (_, k) = t
        .call(
            &t.token,
            "add_knowledge",
            json!({"content": "Test", "kind": "fact",
                   "entities": [{"name": "Linked"}, {"name": "Lonely"}]}),
        )
        .await;
    // Entität mit Kante: ohne force abgelehnt.
    let (err, _) = t
        .call(&t.token, "delete_entity", json!({"name_or_id": "Linked"}))
        .await;
    assert!(err);
    let (err, _) = t
        .call(
            &t.token,
            "delete_entity",
            json!({"name_or_id": "Linked", "force": true}),
        )
        .await;
    assert!(!err);
    let (err, _) = t
        .call(&t.token, "get_entity", json!({"name_or_id": "Linked"}))
        .await;
    assert!(err);
    // Keine Verwaisten vorhanden: Dry-run und echter Lauf liefern eine leere Liste.
    let (err, v) = t
        .call(
            &t.token,
            "cleanup_orphan_entities",
            json!({"dry_run": false}),
        )
        .await;
    assert!(!err);
    assert!(v.as_array().unwrap().is_empty());
    let _ = k;
}

#[tokio::test]
async fn mcp_respects_rights_and_locks() {
    let t = setup();
    let user = Actor {
        owner_id: t.owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    let note = t
        .svc
        .create_note(
            &user,
            NewNote {
                title: "Gesperrt".into(),
                body_md: "text".into(),
                ..Default::default()
            },
        )
        .unwrap();
    let (agent, _) = t
        .svc
        .list_clients(&user)
        .map(|c| (c.iter().find(|c| c.name == "agent").unwrap().id, ()))
        .unwrap();
    t.svc
        .lock_entry(
            &user,
            blossom_service::LockRef {
                kind: blossom_service::EntryKind::Note,
                id: note.id,
                version: None,
            },
        )
        .unwrap();
    let (err, text) = t
        .call(
            &t.token,
            "update_note",
            json!({ "id": note.id.to_string(), "body_md": "x" }),
        )
        .await;
    assert!(err, "{text}");
    assert!(text.to_string().contains("locked by the user"), "{text}");
    t.svc
        .set_client_rights(
            &user,
            agent,
            serde_json::from_value(json!({ "read": false, "delete": false })).unwrap(),
        )
        .unwrap();
    for (tool, args) in [
        ("search", json!({ "query": "text" })),
        ("delete_note", json!({ "id": note.id.to_string() })),
    ] {
        let (err, text) = t.call(&t.token, tool, args).await;
        assert!(err, "{tool}: {text}");
        assert!(text.to_string().contains("no right to"), "{tool}: {text}");
    }
}

#[tokio::test]
async fn mcp_hides_fields_from_recall_graph_tools_and_maintenance() {
    let t = setup();
    let user = Actor {
        owner_id: t.owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    let mut ids = Vec::new();
    for (title, path) in [
        ("Zebra privat", "Privat/a.md"),
        ("Zebra gaming", "Gaming/b.md"),
    ] {
        let n = t
            .svc
            .create_note(
                &user,
                NewNote {
                    title: title.into(),
                    body_md: "zebra".into(),
                    path: Some(path.into()),
                    ..Default::default()
                },
            )
            .unwrap();
        ids.push(n.id.to_string());
    }
    t.svc.list_fields(&user).unwrap(); // leitet die Zuordnung aus den Ordnern ab
    t.svc
        .create_topic(
            &user,
            blossom_service::NewTopic {
                name: "LeeresThemaGeheim".into(),
                field: "gaming".into(),
            },
        )
        .unwrap();
    let agent = t
        .svc
        .list_clients(&user)
        .unwrap()
        .iter()
        .find(|c| c.name == "agent")
        .unwrap()
        .id;
    t.svc
        .set_client_rights(
            &user,
            agent,
            serde_json::from_value(json!({
                "fields": { t.owner.to_string(): ["privat"] }, "unassigned": false
            }))
            .unwrap(),
        )
        .unwrap();
    let (err, r) = t
        .call(&t.token, "recall", json!({ "context": "zebra" }))
        .await;
    assert!(!err, "{r}");
    let text = r.to_string();
    assert!(
        text.contains("Zebra privat") && !text.contains("Zebra gaming"),
        "{text}"
    );
    for (tool, args) in [
        ("explain_node", json!({ "id_or_name": ids[1] })),
        ("affected", json!({ "seed": ids[1] })),
        ("shortest_path", json!({ "src": ids[0], "dst": ids[1] })),
    ] {
        let (err, r) = t.call(&t.token, tool, args).await;
        assert!(err, "{tool}: {r}");
        assert!(!r.to_string().contains("Zebra gaming"), "{tool}: {r}");
    }
    let (_, r) = t.call(&t.token, "graph_insights", json!({})).await;
    assert!(!r.to_string().contains("Zebra gaming"), "{r}");
    let agent_actor = t.svc.authenticate(&t.token).unwrap();
    let report = serde_json::to_string(&t.svc.maintenance_report(&agent_actor).unwrap()).unwrap();
    assert!(!report.contains("Zebra gaming"), "{report}");
    assert!(!report.contains("LeeresThemaGeheim"), "{report}");
    let all = serde_json::to_string(&t.svc.maintenance_report(&user).unwrap()).unwrap();
    assert!(all.contains("LeeresThemaGeheim"), "{all}");
}

#[tokio::test]
async fn mcp_list_unassigned_pages_and_respects_rights() {
    let t = setup();
    let user = Actor {
        owner_id: t.owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    let mut ids = Vec::new();
    for (title, path) in [
        ("Lose eins", "Ablage/a.md"),
        ("Lose zwei", "Ablage/b.md"),
        ("Lose drei", "Ablage/c.md"),
        ("Zugeordnet", "Privat/d.md"),
    ] {
        let n = t
            .svc
            .create_note(
                &user,
                NewNote {
                    title: title.into(),
                    body_md: "text".into(),
                    path: Some(path.into()),
                    ..Default::default()
                },
            )
            .unwrap();
        ids.push(n.id.to_string());
    }
    t.svc.list_fields(&user).unwrap(); // leitet die Zuordnung aus den Ordnern ab

    let (err, p1) = t
        .call(&t.token, "list_unassigned", json!({ "limit": 2 }))
        .await;
    assert!(!err, "{p1}");
    assert_eq!(p1["total"], 3, "{p1}");
    assert_eq!(p1["items"].as_array().unwrap().len(), 2);
    let item = &p1["items"][0];
    assert!(item["id"].is_string() && item["title"].is_string() && item["preview"].is_string());
    assert_eq!(item["kind"], "note");
    let cursor = p1["next_cursor"].as_str().unwrap().to_owned();
    let (_, p2) = t
        .call(
            &t.token,
            "list_unassigned",
            json!({ "limit": 2, "cursor": cursor }),
        )
        .await;
    assert_eq!(p2["items"].as_array().unwrap().len(), 1, "{p2}");
    assert!(p2["next_cursor"].is_null());
    let all = format!("{p1}{p2}");
    assert!(!all.contains("Zugeordnet"), "{all}");

    // Ohne Recht auf nicht zugeordnete Einträge bleibt die Liste leer.
    let agent = t
        .svc
        .list_clients(&user)
        .unwrap()
        .iter()
        .find(|c| c.name == "agent")
        .unwrap()
        .id;
    t.svc
        .set_client_rights(
            &user,
            agent,
            serde_json::from_value(json!({
                "fields": { t.owner.to_string(): ["privat"] }, "unassigned": false
            }))
            .unwrap(),
        )
        .unwrap();
    let (err, r) = t.call(&t.token, "list_unassigned", json!({})).await;
    assert!(!err, "{r}");
    assert_eq!(r["items"].as_array().unwrap().len(), 0, "{r}");
    assert!(!r.to_string().contains("Lose"), "{r}");
}

#[tokio::test]
async fn agents_work_in_granted_teams_via_the_workspace_parameter() {
    let t = setup();
    let user = Actor {
        owner_id: t.owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    let team = t.svc.create_team(&user, "Support").unwrap();
    let agent = t.svc.authenticate(&t.token).unwrap();

    // Ohne Freigabe ist das Team nicht erreichbar, der persönliche Workspace schon.
    let args = json!({"title": "Ticket", "content": "Text", "workspace": "support"});
    let (is_err, out) = t.call(&t.token, "create_note", args.clone()).await;
    assert!(is_err, "{out}");
    let (is_err, list) = t.call(&t.token, "list_workspaces", json!({})).await;
    assert!(!is_err);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["kind"], "personal");

    t.svc
        .set_client_workspaces(&user, agent.client_id.unwrap(), &[team.id])
        .unwrap();
    let (is_err, out) = t.call(&t.token, "create_note", args).await;
    assert!(!is_err, "{out}");
    let (_, list) = t.call(&t.token, "list_workspaces", json!({})).await;
    assert_eq!(list.as_array().unwrap().len(), 2);

    // Die Notiz liegt im Team, nicht im persönlichen Workspace.
    let (_, team_hits) = t
        .call(
            &t.token,
            "search",
            json!({"query": "Ticket", "workspace": team.slug}),
        )
        .await;
    assert_eq!(team_hits.as_array().map(Vec::len), Some(1), "{team_hits}");
    let (_, own_hits) = t.call(&t.token, "search", json!({"query": "Ticket"})).await;
    assert_eq!(own_hits.as_array().map(Vec::len), Some(0), "{own_hits}");

    // Team sperrt Schreiben für Agenten.
    t.svc.set_agent_write(&user, team.id, "off").unwrap();
    let (is_err, _) = t
        .call(
            &t.token,
            "create_note",
            json!({"title": "Nein", "content": "x", "workspace": "support"}),
        )
        .await;
    assert!(is_err);
    let (is_err, _) = t
        .call(
            &t.token,
            "search",
            json!({"query": "Ticket", "workspace": "support"}),
        )
        .await;
    assert!(!is_err);
}

#[tokio::test]
async fn agents_only_propose_transfers_and_the_user_decides() {
    let t = setup();
    let user = Actor {
        owner_id: t.owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    let team = t.svc.create_team(&user, "Support").unwrap();
    let agent = t.svc.authenticate(&t.token).unwrap();
    let note = t
        .svc
        .create_note(
            &user,
            blossom_service::domain::NewNote {
                title: "Entwurf".into(),
                body_md: "Text".into(),
                ..Default::default()
            },
        )
        .unwrap();
    let args = json!({"to": "support", "kind": "note", "id": note.id.to_string()});

    // Ohne Freigabe für das Team gibt es kein Ziel.
    let (is_err, _) = t.call(&t.token, "propose_share", args.clone()).await;
    assert!(is_err);

    t.svc
        .set_client_workspaces(&user, agent.client_id.unwrap(), &[team.id])
        .unwrap();
    let (is_err, out) = t.call(&t.token, "propose_share", args).await;
    assert!(!is_err, "{out}");
    assert_eq!(out["title"], "Entwurf");

    // Es wurde nichts übertragen, nur vorgeschlagen.
    let (_, hits) = t
        .call(
            &t.token,
            "search",
            json!({"query": "Entwurf", "workspace": "support"}),
        )
        .await;
    assert_eq!(hits.as_array().map(Vec::len), Some(0), "{hits}");
    let open = t.svc.list_share_proposals(&user).unwrap();
    assert_eq!(open.len(), 1);
    // Der Agent sieht und entscheidet Vorschläge nie.
    assert!(t.svc.list_share_proposals(&agent).is_err());
    assert!(
        t.svc
            .decide_share_proposal(&agent, open[0].id, true)
            .is_err()
    );

    t.svc
        .decide_share_proposal(&user, open[0].id, true)
        .unwrap();
    let (_, hits) = t
        .call(
            &t.token,
            "search",
            json!({"query": "Entwurf", "workspace": "support"}),
        )
        .await;
    assert_eq!(hits.as_array().map(Vec::len), Some(1), "{hits}");
    assert!(t.svc.list_share_proposals(&user).unwrap().is_empty());
    assert!(
        t.svc
            .decide_share_proposal(&user, open[0].id, true)
            .is_err()
    );
}
