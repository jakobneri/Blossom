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
        "link",
        "recall",
        "shortest_path",
        "explain_node",
        "affected",
        "graph_insights",
    ] {
        assert!(names.contains(&n), "missing tool {n}");
    }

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
