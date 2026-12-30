use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use blossom_service::{ClientKind, Service, Store, domain::Scope};
use serde_json::{Value, json};
use tower::ServiceExt;

struct App {
    router: Router,
    svc: Arc<Service>,
    admin: String,
    reader: String,
}

fn app() -> App {
    let svc = Service::new(Store::open_in_memory().unwrap())
        .with_metrics(blossom_service::MetricsConfig::default(), |_| {});
    let owner = svc.ensure_owner("jakob@example.com").unwrap();
    svc.use_start_fields(owner).unwrap();
    let (_, admin) = svc
        .create_api_token(owner, "test admin", ClientKind::Web, &[Scope::Admin])
        .unwrap();
    let (_, reader) = svc
        .create_api_token(
            owner,
            "reader",
            ClientKind::Agent,
            &[Scope::NotesRead, Scope::KnowledgeRead],
        )
        .unwrap();
    let svc = Arc::new(svc);
    App {
        // Wie in blossomd: Statistik-Layer außen um den Router.
        router: blossom_api::router(Arc::clone(&svc)).layer(axum::middleware::from_fn_with_state(
            Arc::clone(&svc),
            blossom_api::metrics::layer,
        )),
        svc,
        admin,
        reader,
    }
}

impl App {
    async fn call(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), 4 * 1024 * 1024).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn call_ws(
        &self,
        method: Method,
        uri: &str,
        token: &str,
        workspace: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header("x-workspace", workspace);
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), 4 * 1024 * 1024).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn admin(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        self.call(method, uri, Some(&self.admin.clone()), body)
            .await
    }
}

#[tokio::test]
async fn health_and_openapi_are_public() {
    let app = app();
    for path in ["/health", "/api/v1/health"] {
        let (status, json) = app.call(Method::GET, path, None, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(json["status"], "ok");
        assert_eq!(json["database"]["ok"], true);
    }
    let (status, doc) = app
        .call(Method::GET, "/api/v1/openapi.json", None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(doc["paths"]["/notes/{id}"]["patch"].is_object());
    assert!(doc["components"]["securitySchemes"]["bearer"].is_object());
    assert!(doc["components"]["schemas"]["Note"].is_object());
}

#[tokio::test]
async fn auth_is_required() {
    let app = app();
    let res = app
        .router
        .clone()
        .oneshot(Request::get("/api/v1/notes").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(res.headers()[header::WWW_AUTHENTICATE], "Bearer");
    let (status, json) = app
        .call(Method::GET, "/api/v1/notes", Some("bls_wrong"), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json["error"], "unauthorized");
}

#[tokio::test]
async fn note_lifecycle() {
    let app = app();
    let (status, note) = app
        .admin(
            Method::POST,
            "/api/v1/notes",
            Some(json!({"title": "Idee", "body_md": "Hallo", "tags": ["Rust"]})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(note["path"], "Inbox/Idee.md");
    assert_eq!(note["source"], "web");
    let id = note["id"].as_str().unwrap().to_owned();

    let (status, got) = app
        .admin(Method::GET, &format!("/api/v1/notes/{id}"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["tags"], json!(["rust"]));

    let (status, got) = app
        .admin(
            Method::GET,
            "/api/v1/notes/by-path?path=Inbox%2FIdee.md",
            None,
        )
        .await;
    assert_eq!(
        (status, got["id"].as_str()),
        (StatusCode::OK, Some(id.as_str()))
    );

    let uri = format!("/api/v1/notes/{id}");
    let (status, upd) = app
        .admin(
            Method::PATCH,
            &uri,
            Some(json!({"version": 1, "path": "Projekte/Idee.md"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(upd["version"], 2);

    let (status, err) = app
        .admin(
            Method::PATCH,
            &uri,
            Some(json!({"version": 1, "title": "alt"})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(err["current_version"], 2);

    let (status, err) = app
        .admin(Method::PATCH, &uri, Some(json!({"bogus": 1})))
        .await;
    assert!(status.is_client_error(), "{err}");

    let (status, _) = app
        .admin(Method::DELETE, &format!("{uri}?version=2"), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, list) = app.admin(Method::GET, "/api/v1/notes", None).await;
    assert_eq!(list.as_array().unwrap().len(), 0);

    let (_, revs) = app
        .admin(Method::GET, &format!("{uri}/revisions"), None)
        .await;
    assert_eq!(revs.as_array().unwrap().len(), 3);
    let (status, restored) = app
        .admin(
            Method::POST,
            &format!("{uri}/revisions/2/restore?version=3"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restored["path"], "Projekte/Idee.md");
    assert!(restored["deleted_at"].is_null());

    let (status, _) = app
        .admin(Method::GET, "/api/v1/notes/not-a-uuid", None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn folders_and_validation() {
    let app = app();
    app.admin(
        Method::POST,
        "/api/v1/notes",
        Some(json!({"title": "a", "path": "P/Q/"})),
    )
    .await;
    let (status, _) = app
        .admin(
            Method::POST,
            "/api/v1/folders",
            Some(json!({"path": "Leer"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, tree) = app.admin(Method::GET, "/api/v1/folders", None).await;
    let paths: Vec<_> = tree
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["Leer", "P", "P/Q"]);
    let (_, listing) = app
        .admin(Method::GET, "/api/v1/folders/list?path=P", None)
        .await;
    assert_eq!(listing["folders"][0]["path"], "P/Q");
    let (status, _) = app
        .admin(Method::DELETE, "/api/v1/folders?path=P", None)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = app
        .admin(Method::DELETE, "/api/v1/folders?path=Leer", None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, err) = app
        .admin(
            Method::POST,
            "/api/v1/notes",
            Some(json!({"title": "x", "path": "../etc/passwd"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err["error"], "invalid");
}

#[tokio::test]
async fn knowledge_and_scopes() {
    let app = app();
    let (status, k) = app
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({"content": "Jakob nutzt einen Pi 5", "kind": "fact"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(k.get("duplicate").is_none());
    let (status, dup) = app
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({"content": "Jakob nutzt einen Pi 5."})),
        )
        .await;
    assert_eq!(
        (status, &dup["id"], dup["duplicate"]["reason"].as_str()),
        (StatusCode::OK, &k["id"], Some("text"))
    );
    let uri = format!("/api/v1/knowledge/{}", k["id"].as_str().unwrap());
    let (status, k) = app
        .admin(
            Method::PATCH,
            &uri,
            Some(json!({"version": 1, "scope": "setup"})),
        )
        .await;
    assert_eq!(
        (status, k["scope"].as_str()),
        (StatusCode::OK, Some("setup"))
    );

    let reader = app.reader.clone();
    let (status, _) = app.call(Method::GET, &uri, Some(&reader), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, err) = app
        .call(
            Method::POST,
            "/api/v1/knowledge",
            Some(&reader),
            Some(json!({"content": "x"})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(err["error"], "forbidden");
    let (status, _) = app
        .call(Method::GET, "/api/v1/audit", Some(&reader), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, audit) = app.admin(Method::GET, "/api/v1/audit?limit=2", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(audit[0]["action"], "knowledge.update");

    let (_, clients) = app.admin(Method::GET, "/api/v1/clients", None).await;
    let reader_id = clients
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "reader")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _) = app
        .admin(
            Method::DELETE,
            &format!("/api/v1/clients/{reader_id}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = app.call(Method::GET, &uri, Some(&reader), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rate_limit_and_security_headers() {
    use blossom_api::harden::{Harden, HardenConfig, layer};
    let a = app();
    let router = a.router.clone().layer(axum::middleware::from_fn_with_state(
        Harden::new(HardenConfig {
            requests_per_minute: 2,
            hsts: true,
            ..Default::default()
        }),
        layer,
    ));
    let get = |token: &str| {
        Request::get("/api/v1/notes")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap()
    };
    for _ in 0..2 {
        let res = router.clone().oneshot(get(&a.reader)).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let h = res.headers();
        assert_eq!(h["x-content-type-options"], "nosniff");
        assert!(
            h["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("default-src 'none'")
        );
        assert!(h.contains_key(header::STRICT_TRANSPORT_SECURITY));
    }
    let res = router.clone().oneshot(get(&a.reader)).await.unwrap();
    assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(res.headers().contains_key(header::RETRY_AFTER));
    assert_eq!(res.headers()["x-frame-options"], "DENY");
    // Anderer Client hat ein eigenes Kontingent.
    let res = router.oneshot(get(&a.admin)).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn search_and_entities() {
    let a = app();
    let (s, _) = a
        .call(
            Method::POST,
            "/api/v1/notes",
            Some(&a.admin),
            Some(
                json!({"title": "Pi", "body_md": "Läuft mit Cloudflare Tunnel",
                        "tags": ["ops"], "entities": [{"name": "Raspberry Pi", "type": "device"}]}),
            ),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, hits) = a
        .call(
            Method::GET,
            "/api/v1/search?q=tunnel&tags=ops,x",
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(hits.as_array().unwrap().is_empty());
    let (_, hits) = a
        .call(
            Method::GET,
            "/api/v1/search?q=tunnel&tags=ops",
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(hits[0]["title"], "Pi");
    assert_eq!(hits[0]["source"], "web");
    let (s, e) = a
        .call(
            Method::GET,
            "/api/v1/entities/raspberry%20pi",
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(e["entity"]["type"], "device");
    assert_eq!(e["notes"][0]["label"], "Pi");
}

#[tokio::test]
async fn graph_neighbors_and_merge() {
    let a = app();
    for (title, ent) in [("A", "Raspberry Pi"), ("B", "Raspbery Pi")] {
        let (s, _) = a
            .call(
                Method::POST,
                "/api/v1/notes",
                Some(&a.admin),
                Some(json!({"title": title, "body_md": "x", "entities": [{"name": ent}]})),
            )
            .await;
        assert_eq!(s, StatusCode::CREATED);
    }
    let (s, g) = a
        .call(
            Method::GET,
            "/api/v1/graph?layers=notes,entities",
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(g["nodes"].as_array().unwrap().len(), 4);
    assert_eq!(g["truncated"], false);
    let note_a = g["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["label"] == "A")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (s, n) = a
        .call(
            Method::GET,
            &format!("/api/v1/graph/node/note/{note_a}/neighbors?depth=2"),
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(n["nodes"].as_array().unwrap().len(), 2);

    let (s, sug) = a
        .call(
            Method::GET,
            "/api/v1/entities/suggestions",
            Some(&a.admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let from = sug[0]["b"]["id"].as_str().unwrap().to_owned();
    let into = sug[0]["a"]["id"].as_str().unwrap().to_owned();
    let (s, _) = a
        .call(
            Method::POST,
            &format!("/api/v1/entities/{from}/merge"),
            Some(&a.reader),
            Some(json!({"into": into})),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, e) = a
        .call(
            Method::POST,
            &format!("/api/v1/entities/{from}/merge"),
            Some(&a.admin),
            Some(json!({"into": into})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(e["aliases"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn requests_show_up_in_stats() {
    let a = app();
    let (s, _) = a
        .call(Method::GET, "/api/v1/notes", Some(&a.reader), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = a
        .call(
            Method::GET,
            "/api/v1/notes/01a2520f-5a27-73a9-931f-414feb0bc0f1",
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = a
        .call(Method::GET, "/api/v1/stats", Some(&a.reader), None)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    a.svc.flush_metrics().unwrap();

    let (s, stats) = a.admin(Method::GET, "/api/v1/stats?days=1", None).await;
    assert_eq!(s, StatusCode::OK);
    let names: Vec<&str> = stats["endpoints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"GET /api/v1/notes"), "{names:?}");
    assert!(names.contains(&"GET /api/v1/notes/{id}"), "{names:?}");
    assert_eq!(stats["overview"]["errors"], 2);
    let reader = stats["clients"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "reader")
        .unwrap();
    assert_eq!(reader["requests"], 3);
}

#[tokio::test]
async fn code_graphs_lifecycle_and_body_limits() {
    let a = app();

    let (_, doc) = a
        .call(Method::GET, "/api/v1/openapi.json", None, None)
        .await;
    assert!(doc["paths"]["/code-graphs"]["post"].is_object());
    assert!(doc["paths"]["/code-graphs"]["get"].is_object());
    assert!(doc["paths"]["/code-graphs/symbols"]["get"].is_object());
    assert!(doc["paths"]["/code-graphs/{id}"]["get"].is_object());
    assert!(doc["paths"]["/code-graphs/{id}"]["delete"].is_object());
    assert!(doc["paths"]["/code-graphs/{id}/graph"]["get"].is_object());
    assert!(doc["components"]["schemas"]["CodeGraph"].is_object());
    assert!(doc["components"]["schemas"]["CodeGraphView"].is_object());
    assert!(doc["components"]["schemas"]["CodeSymbolHit"].is_object());

    let graph_json = json!({
        "schema_version": 1,
        "built_at_commit": "abc1234",
        "graphify_version": "0.3.2",
        "nodes": [
            {"id": "src/lib.rs", "label": "lib.rs", "file_type": "code", "community": 0},
            {"id": "README.md", "label": "README", "file_type": "doc", "community": 0}
        ],
        "links": [
            {"source": "README.md", "target": "src/lib.rs", "relation": "references", "confidence": "INFERRED"}
        ]
    });

    // reader (notes:read, knowledge:read) darf nicht importieren.
    let (s, _) = a
        .call(
            Method::POST,
            "/api/v1/code-graphs?name=Blossom&project=Blossom",
            Some(&a.reader),
            Some(graph_json.clone()),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, created) = a
        .admin(
            Method::POST,
            "/api/v1/code-graphs?name=Blossom&project=Blossom&repo_url=https%3A%2F%2Fexample.com%2FB",
            Some(graph_json.clone()),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(created["version"], 1);
    assert_eq!(created["node_count"], 2);
    assert_eq!(created["edge_count"], 1);
    assert!(created["entity_id"].is_string());
    let id = created["id"].as_str().unwrap().to_owned();

    // Re-Import ersetzt denselben Graph (200 OK, version = 2).
    let (s, replaced) = a
        .admin(
            Method::POST,
            "/api/v1/code-graphs?name=Blossom&project=Blossom",
            Some(graph_json),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(replaced["id"], id);
    assert_eq!(replaced["version"], 2);

    // reader darf lesen.
    let (s, list) = a
        .call(Method::GET, "/api/v1/code-graphs", Some(&a.reader), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);

    let (s, got) = a
        .call(
            Method::GET,
            &format!("/api/v1/code-graphs/{id}"),
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(got["name"], "Blossom");

    // Hauptgraph enthält Code-Node mit Kante zur Projekt-Entität; Detail-Graph liefert Symbole + Limit.
    let (s, main_g) = a
        .call(Method::GET, "/api/v1/graph", Some(&a.reader), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    let code_n = main_g["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["kind"] == "code" && n["id"] == id)
        .expect("code node in /api/v1/graph");
    assert_eq!(code_n["label"], "Blossom");
    assert_eq!(code_n["detail"], "2 Symbole");

    let (s, cg_view) = a
        .call(
            Method::GET,
            &format!("/api/v1/code-graphs/{id}/graph?limit=1"),
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(cg_view["truncated"], true);
    assert_eq!(cg_view["nodes"].as_array().unwrap().len(), 1);

    // Fokus auf schwach verknüpften Knoten hält ihn im gekürzten Graph; unbekannter Fokus gibt 404.
    let (s, focused) = a
        .call(
            Method::GET,
            &format!("/api/v1/code-graphs/{id}/graph?limit=1&focus=README.md"),
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(focused["nodes"][0]["id"], "README.md");

    let (s, _) = a
        .call(
            Method::GET,
            &format!("/api/v1/code-graphs/{id}/graph?focus=missing"),
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Symbolsuche: kollidiert nicht mit `/code-graphs/{id}`, Validierung für `q`.
    let (s, hits) = a
        .call(
            Method::GET,
            &format!("/api/v1/code-graphs/symbols?q=lib&graph={id}"),
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(hits[0]["key"], "src/lib.rs");
    assert_eq!(hits[0]["graph_name"], "Blossom");

    let (s, _) = a
        .call(
            Method::GET,
            "/api/v1/code-graphs/symbols?q=a",
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // Body-Limit: > 2 MiB funktioniert NUR auf POST /api/v1/code-graphs (bis 16 MiB).
    let pad = "a".repeat(3 * 1024 * 1024);
    let big_graph = json!({
        "schema_version": 1,
        "nodes": [{"id": "n1", "label": "n1", "extra": pad}],
        "links": []
    });
    let (s, big_res) = a
        .admin(
            Method::POST,
            "/api/v1/code-graphs?name=BigGraph",
            Some(big_graph),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::CREATED,
        "3 MiB graph upload failed: {big_res}"
    );

    let big_note_req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/notes")
        .header(header::AUTHORIZATION, format!("Bearer {}", a.admin))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(format!(
            r#"{{"title":"big","body_md":"{pad}"}}"#
        )))
        .unwrap();
    let res = a.router.clone().oneshot(big_note_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let too_big_req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/code-graphs?name=TooBig")
        .header(header::AUTHORIZATION, format!("Bearer {}", a.admin))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(vec![b' '; 17 * 1024 * 1024]))
        .unwrap();
    let res = a.router.clone().oneshot(too_big_req).await.unwrap();
    assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Löschen: reader verboten, admin erlaubt, danach 404 auf GET.
    let (s, _) = a
        .call(
            Method::DELETE,
            &format!("/api/v1/code-graphs/{id}"),
            Some(&a.reader),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, del) = a
        .admin(
            Method::DELETE,
            &format!("/api/v1/code-graphs/{id}?version=2"),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(del["deleted_at"].is_i64());

    let (s, _) = a
        .admin(Method::GET, &format!("/api/v1/code-graphs/{id}"), None)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn settings_file_roundtrip() {
    let app = app();
    let (status, schema) = app
        .admin(Method::GET, "/api/v1/settings/schema", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(schema["fields"].as_array().unwrap().len() > 50);
    let (status, s) = app.admin(Method::GET, "/api/v1/settings", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(s["version"], 0);

    // Ganze Datei ersetzen (Rohansicht), dann gezielt ändern: Kommentar bleibt.
    let (status, s) = app
        .admin(
            Method::PATCH,
            "/api/v1/settings",
            Some(json!({"version": 0, "toml": "# Spielwiese\n[graph.physics]\nrepulsion = 60\n"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{s}");
    let (status, s) = app
        .admin(
            Method::PATCH,
            "/api/v1/settings",
            Some(json!({"version": 1, "set": {"graph.shapes.note": "icosahedron"}})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{s}");
    assert_eq!(s["version"], 2);
    assert!(s["toml"].as_str().unwrap().starts_with("# Spielwiese"));
    assert_eq!(s["values"]["graph"]["physics"]["repulsion"], 60.0);
    assert_eq!(s["values"]["graph"]["shapes"]["note"], "icosahedron");

    let (status, err) = app
        .admin(
            Method::PATCH,
            "/api/v1/settings",
            Some(json!({"toml": "[graph.physics]\nwarp = 9\n"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("graph.physics.warp")
    );
    let (status, _) = app
        .admin(
            Method::PATCH,
            "/api/v1/settings",
            Some(json!({"version": 1, "reset": ["*"]})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Nur lesen darf der Reader, schreiben nicht.
    let reader = app.reader.clone();
    let (status, _) = app
        .call(Method::GET, "/api/v1/settings", Some(&reader), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = app
        .call(
            Method::PATCH,
            "/api/v1/settings",
            Some(&reader),
            Some(json!({"reset": ["*"]})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (_, audit) = app.admin(Method::GET, "/api/v1/audit", None).await;
    assert_eq!(audit[0]["action"], "settings.update");
}

#[tokio::test]
async fn knowledge_validity_supersedes_and_related_http() {
    let a = app();
    let now_ms = blossom_service::domain::now();

    let (s, old) = a
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({
                "content": "Blossom nutzt Port 8081 im Heimnetz.",
                "entities": [{"name": "Blossom"}]
            })),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let old_id = old["id"].as_str().unwrap().to_owned();

    // Verwandter Fakt ohne Dublette -> related + hint in 201-Antwort.
    let (s, rel_res) = a
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({
                "content": "Blossom nutzt Port 9090 im Heimnetz.",
                "entities": [{"name": "Blossom"}]
            })),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(rel_res["related"][0]["id"], old_id);
    assert!(rel_res["hint"].as_str().unwrap().contains("supersedes"));

    // Ablösen mit supersedes -> alter Eintrag abgelaufen, neuer trägt supersedes.
    let (s, new_res) = a
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({
                "content": "Blossom läuft jetzt auf Port 8161.",
                "entities": [{"name": "Blossom"}],
                "supersedes": old_id
            })),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let new_id = new_res["id"].as_str().unwrap().to_owned();

    // GET /knowledge/{id} und GET /entities/{id} enthalten supersedes/superseded_by.
    let (s, old_got) = a
        .admin(Method::GET, &format!("/api/v1/knowledge/{old_id}"), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(old_got["superseded_by"]["id"], new_id);

    let (s, new_got) = a
        .admin(Method::GET, &format!("/api/v1/knowledge/{new_id}"), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(new_got["supersedes"]["id"], old_id);

    let (s, ent_got) = a.admin(Method::GET, "/api/v1/entities/Blossom", None).await;
    assert_eq!(s, StatusCode::OK);
    let ent_old = ent_got["knowledge"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == old_id)
        .unwrap();
    assert_eq!(ent_old["superseded_by"]["id"], new_id);

    // Abgelaufenen Eintrag erneut ablösen -> 409 Conflict.
    let (s, _) = a
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({"content": "Nochmal", "supersedes": old_id})),
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);

    // Unbekannte ID -> 404.
    let (s, _) = a
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({"content": "Fehlt", "supersedes": blossom_service::domain::Id::new()})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // /search ohne vs. mit include_expired=true.
    let (s, hits) = a.admin(Method::GET, "/api/v1/search?q=8081", None).await;
    assert_eq!(s, StatusCode::OK);
    assert!(hits.as_array().unwrap().is_empty());

    let (s, hits_all) = a
        .admin(
            Method::GET,
            "/api/v1/search?q=8081&include_expired=true",
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(hits_all[0]["id"], old_id);
    assert_eq!(hits_all[0]["expired"], true);

    // /graph zeigt abgelaufenen Eintrag mit expired: true.
    let (s, graph) = a.admin(Method::GET, "/api/v1/graph", None).await;
    assert_eq!(s, StatusCode::OK);
    let node_old = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == old_id)
        .unwrap();
    assert_eq!(node_old["expired"], true);

    // GET /knowledge enthält ebenfalls supersedes/superseded_by.
    let (s, k_list) = a.admin(Method::GET, "/api/v1/knowledge", None).await;
    assert_eq!(s, StatusCode::OK);
    let list_old = k_list
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == old_id)
        .unwrap();
    assert_eq!(list_old["superseded_by"]["id"], new_id);
    let list_new = k_list
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == new_id)
        .unwrap();
    assert_eq!(list_new["supersedes"]["id"], old_id);

    let _ = now_ms;
}

#[tokio::test]
async fn maintenance_endpoint_auth_and_report() {
    let a = app();
    let (s, _) = a.call(Method::GET, "/api/v1/maintenance", None, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    let owner = a.svc.ensure_owner("jakob@example.com").unwrap();
    let (_, notes_only) = a
        .svc
        .create_api_token(owner, "notes", ClientKind::Agent, &[Scope::NotesRead])
        .unwrap();
    let (s, _) = a
        .call(Method::GET, "/api/v1/maintenance", Some(&notes_only), None)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, old) = a
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({
                "content": "Blossom läuft lokal auf Port 8081.",
                "entities": [{"name": "Blossom"}]
            })),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let old_id = old["id"].as_str().unwrap().to_owned();

    let (s, new_k) = a
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({
                "content": "Blossom läuft lokal jetzt auf Port 8161.",
                "entities": [{"name": "Blossom"}],
                "supersedes": old_id
            })),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let new_id = new_k["id"].as_str().unwrap().to_owned();

    // Verwaiste Entität anlegen: temporär verknüpfen und Kante wieder entfernen.
    let (s, holder) = a
        .admin(
            Method::POST,
            "/api/v1/knowledge",
            Some(json!({
                "content": "Temporärer Fakt",
                "entities": [{"name": "VerwaistHttp"}]
            })),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let holder_id = holder["id"].as_str().unwrap();
    let (s, _) = a
        .admin(
            Method::PATCH,
            &format!("/api/v1/knowledge/{holder_id}"),
            Some(json!({"version": 1, "entities": []})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);

    // Mit knowledge:read-Token abrufbar.
    let (s, report) = a
        .call(Method::GET, "/api/v1/maintenance", Some(&a.reader), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(report["expired"]["total"], 1);
    assert_eq!(report["expired"]["items"][0]["id"], old_id);
    assert_eq!(report["expired"]["items"][0]["superseded_by"]["id"], new_id);
    assert_eq!(report["orphan_entities"]["total"], 1);
    assert_eq!(
        report["orphan_entities"]["items"][0]["name"],
        "VerwaistHttp"
    );
    assert!(report["possible_duplicates"]["items"].is_array());
    assert!(report["possible_conflicts"]["items"].is_array());
    assert!(report["merge_suggestions"]["items"].is_array());

    // OpenAPI enthält /maintenance.
    let (s, doc) = a
        .call(Method::GET, "/api/v1/openapi.json", None, None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(doc["paths"]["/maintenance"]["get"].is_object());
}

#[tokio::test]
async fn browser_setup_flow_over_http() {
    let svc = Arc::new(Service::new(Store::open_in_memory().unwrap()));
    let token = svc.begin_setup().unwrap().unwrap();
    let router = blossom_api::router(Arc::clone(&svc));
    let post = |uri: &str, body: Value| {
        Request::post(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let res = router
        .clone()
        .oneshot(
            Request::get("/api/v1/setup/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let bad = json!({"token": "x", "methods": ["local"], "email": "a@b.de", "password": "long-enough-pw"});
    let res = router
        .clone()
        .oneshot(post("/api/v1/setup", bad))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let ok = json!({"token": token, "methods": ["local"], "email": "a@b.de", "password": "long-enough-pw"});
    let res = router
        .clone()
        .oneshot(post("/api/v1/setup", ok))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers().get(header::SET_COOKIE).is_some());

    let login = json!({"email": "a@b.de", "password": "long-enough-pw"});
    let res = router
        .clone()
        .oneshot(post("/api/v1/session/login", login))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let wrong = json!({"email": "a@b.de", "password": "wrong-password-x"});
    let res = router
        .oneshot(post("/api/v1/session/login", wrong))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn vault_import_runs_as_job_and_is_repeatable() {
    use std::io::Write;
    let app = app();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    w.start_file("V/Idee.md", opts).unwrap();
    w.write_all(b"---\ntags: [x]\n---\nHallo [[Plan]]").unwrap();
    w.start_file("V/Plan.md", opts).unwrap();
    w.write_all(b"Plan").unwrap();
    let zip = w.finish().unwrap().into_inner();

    let post = |query: &str| {
        let req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/v1/import/vault?{query}"))
            .header(header::AUTHORIZATION, format!("Bearer {}", app.admin))
            .header(header::CONTENT_TYPE, "application/zip")
            .body(Body::from(zip.clone()))
            .unwrap();
        let router = app.router.clone();
        async move {
            let res = router.oneshot(req).await.unwrap();
            let status = res.status();
            let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap())
        }
    };

    let (status, preview) = post("dry_run=true&folder=Import").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (preview["total"].as_u64(), preview["create"].as_u64()),
        (Some(2), Some(2))
    );

    let (status, job) = post("folder=Import").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let uri = format!("/api/v1/import/{}", job["id"].as_str().unwrap());
    let mut done = Value::Null;
    for _ in 0..100 {
        let (_, j) = app.admin(Method::GET, &uri, None).await;
        if j["status"] != "running" {
            done = j;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(done["report"]["create"], 2);

    let (_, again) = post("dry_run=true&folder=Import").await;
    assert_eq!(again["unchanged"], 2);
    let (status, _) = app.admin(Method::GET, "/api/v1/import", None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn teams_and_workspace_header() {
    let app = app();
    let (status, personal) = app.admin(Method::GET, "/api/v1/workspaces", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(personal.as_array().unwrap().len(), 1);
    assert_eq!(personal[0]["kind"], "personal");

    let (status, team) = app
        .admin(
            Method::POST,
            "/api/v1/workspaces",
            Some(json!({"name": "Support"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(team["slug"], "support");
    assert_eq!(team["role"], "owner");

    // Ohne Header landet die Notiz im persönlichen, mit Header im Team-Workspace.
    let (status, _) = app
        .admin(
            Method::POST,
            "/api/v1/notes",
            Some(json!({"title": "Privat", "body_md": "x"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = app
        .call_ws(
            Method::POST,
            "/api/v1/notes",
            &app.admin,
            "support",
            Some(json!({"title": "Team", "body_md": "y"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, mine) = app.admin(Method::GET, "/api/v1/notes", None).await;
    let (_, shared) = app
        .call_ws(Method::GET, "/api/v1/notes", &app.admin, "support", None)
        .await;
    assert_eq!(mine.as_array().unwrap().len(), 1);
    assert_eq!(mine[0]["title"], "Privat");
    assert_eq!(shared.as_array().unwrap().len(), 1);
    assert_eq!(shared[0]["title"], "Team");

    // Unbekannter Workspace: 404.
    let (status, _) = app
        .call_ws(
            Method::GET,
            "/api/v1/notes",
            &app.admin,
            "gibt-es-nicht",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let id = team["id"].as_str().unwrap();
    let (status, members) = app
        .admin(
            Method::GET,
            &format!("/api/v1/workspaces/{id}/members"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(members[0]["email"], "jakob@example.com");
    assert_eq!(members[0]["role"], "owner");
}

#[tokio::test]
async fn fields_and_read_marks() {
    let app = app();
    let (status, v) = app.admin(Method::GET, "/api/v1/fields", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v["fields"].as_array().unwrap().len(), 5);
    assert_eq!(v["fields"][4]["id"], "arbeit");
    assert_eq!(v["fields"][0]["newest"], json!([]));
    assert_eq!(v["fields"][0]["tones"]["day"], "#f7bccb");
    assert_eq!(v["unassigned"], json!({"entries": 0, "new_entries": 0}));
    assert_eq!(v["settings_version"], 0);
    let (status, _) = app.call(Method::GET, "/api/v1/fields", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Eine Notiz von einem Agenten ist neu, bis der Nutzer sie liest.
    let owner = app.svc.ensure_owner("jakob@example.com").unwrap();
    let (_, writer) = app
        .svc
        .create_api_token(
            owner,
            "writer",
            ClientKind::Agent,
            &[Scope::NotesWrite, Scope::NotesRead],
        )
        .unwrap();
    let (status, note) = app
        .call(
            Method::POST,
            "/api/v1/notes",
            Some(&writer),
            Some(json!({"title": "Neu", "body_md": "x"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, v) = app.admin(Method::GET, "/api/v1/fields", None).await;
    assert_eq!(v["unassigned"], json!({"entries": 1, "new_entries": 1}));
    let read = json!({"items": [{"kind": "note", "id": note["id"], "version": 1}]});
    let (status, _) = app
        .admin(Method::POST, "/api/v1/entries/read", Some(read.clone()))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, v) = app.admin(Method::GET, "/api/v1/fields", None).await;
    assert_eq!(v["unassigned"], json!({"entries": 1, "new_entries": 0}));
    // Unbekannte Schlüssel in der Anfrage lehnt der Server ab.
    let (status, _) = app
        .admin(
            Method::POST,
            "/api/v1/entries/read",
            Some(json!({"items": [], "extra": 1})),
        )
        .await;
    assert!(status.is_client_error());

    // Felder ändern: Nutzer ja, Agent nein, ungültig 422.
    let patch = |fields: Value| json!({"set": {"ui.fields": fields}});
    let ok = patch(json!([{"name": "Reisen"}, {"name": "Garten", "color": "oklch(0.8 0.15 120)"}]));
    let (status, _) = app
        .call(
            Method::PATCH,
            "/api/v1/settings",
            Some(&writer),
            Some(ok.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, s) = app.admin(Method::PATCH, "/api/v1/settings", Some(ok)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(s["values"]["ui"]["fields"][0]["id"], "reisen");
    let (_, v) = app.admin(Method::GET, "/api/v1/fields", None).await;
    assert_eq!(v["fields"].as_array().unwrap().len(), 2);
    assert_eq!(v["settings_version"], 1);
    let many: Vec<Value> = (0..13).map(|i| json!({"name": format!("F{i}")})).collect();
    let (status, e) = app
        .admin(Method::PATCH, "/api/v1/settings", Some(patch(json!(many))))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(e["error"], "invalid");

    // Fremder Workspace: 404.
    let (status, _) = app
        .call_ws(
            Method::GET,
            "/api/v1/fields",
            &app.admin,
            &blossom_service::domain::Id::new().to_string(),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn entries_list_detail_and_field_search() {
    let app = app();
    let (_, n) = app
        .admin(
            Method::POST,
            "/api/v1/notes",
            Some(json!({"title": "Plane", "path": "Projekte/Garten/Plane.md", "body_md": "Die Plane hält Regen ab."})),
        )
        .await;
    app.admin(Method::GET, "/api/v1/fields", None).await; // leitet ab
    let (status, list) = app
        .admin(Method::GET, "/api/v1/entries?field=projekte", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["placement"]["field"], "projekte");
    assert_eq!(list["items"][0]["placement"]["origin"], "derived");
    assert!(list["next_cursor"].is_null());
    let (status, _) = app
        .admin(Method::GET, "/api/v1/entries?unassigned=true&field=x", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let uri = format!("/api/v1/entries/note/{}", n["id"].as_str().unwrap());
    let (status, d) = app.admin(Method::GET, &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(d["text"], "Die Plane hält Regen ab.");
    assert_eq!(d["path"], "Projekte/Garten/Plane.md");
    let (status, _) = app
        .admin(
            Method::GET,
            "/api/v1/entries/knowledge/019b4c00-0000-7000-8000-000000000001",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, s) = app
        .admin(Method::GET, "/api/v1/search/fields?q=Plane", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(s["groups"][0]["field"], "projekte");
    assert_eq!(s["best"]["id"], n["id"]);
}

#[tokio::test]
async fn assign_rules_and_suggest() {
    let app = app();
    let (_, n) = app
        .admin(
            Method::POST,
            "/api/v1/notes",
            Some(json!({"title": "Router tauschen", "body_md": "Der Router braucht Strom."})),
        )
        .await;
    let id = n["id"].as_str().unwrap().to_owned();
    app.admin(Method::GET, "/api/v1/fields", None).await;
    // zuordnen mit neuem Thema
    let (st, r) = app
        .admin(
            Method::POST,
            "/api/v1/entries/assign",
            Some(json!({"items": [{"kind": "note", "id": id}],
                "target": {"field": "netzwerk", "new_topic": "Heimnetz"}})),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    assert_eq!(r["items"][0]["placement"]["field"], "netzwerk");
    assert_eq!(r["items"][0]["placement"]["topic"]["name"], "Heimnetz");
    assert_eq!(r["items"][0]["placement"]["origin"], "user");
    // veraltete Version → 409 mit Liste
    let (st, c) = app
        .admin(
            Method::POST,
            "/api/v1/entries/assign",
            Some(json!({"items": [{"kind": "note", "id": id, "version": 1}],
                "target": {"field": "gaming"}})),
        )
        .await;
    assert_eq!(st, StatusCode::CONFLICT, "{c}");
    assert_eq!(c["conflicts"][0]["id"], id.as_str());
    // zurücknehmen
    let (st, back) = app
        .admin(
            Method::POST,
            "/api/v1/entries/assign",
            Some(r["undo"].clone()),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{back}");
    assert!(back["items"][0]["placement"].is_null());
    // Regel
    let (st, rule) = app
        .admin(
            Method::POST,
            "/api/v1/rules",
            Some(json!({"words": ["router"], "target": {"field": "netzwerk"}})),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{rule}");
    assert_eq!(rule["assigned"], 1);
    let (_, list) = app.admin(Method::GET, "/api/v1/rules", None).await;
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    let (_, s) = app
        .admin(
            Method::POST,
            "/api/v1/entries/suggest",
            Some(json!({"text": "Neuer Router im Keller"})),
        )
        .await;
    assert_eq!(s["suggestion"]["field"], "netzwerk");
    assert_eq!(s["suggestion"]["reason"], "rule");
    let uri = format!("/api/v1/rules/{}", rule["rule"]["id"].as_str().unwrap());
    let (st, _) = app.admin(Method::DELETE, &uri, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn topics_create_rename_move_merge_delete() {
    let app = app();
    app.admin(Method::GET, "/api/v1/fields", None).await;
    let (st, a) = app
        .admin(
            Method::POST,
            "/api/v1/topics",
            Some(json!({"name": "Beete", "field": "projekte"})),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{a}");
    let (st, dup) = app
        .admin(
            Method::POST,
            "/api/v1/topics",
            Some(json!({"name": "beete", "field": "projekte"})),
        )
        .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(dup["error"], "topic_exists");
    // gleicher Name in anderem Feld ist erlaubt
    let (st, b) = app
        .admin(
            Method::POST,
            "/api/v1/topics",
            Some(json!({"name": "Beete", "field": "privat"})),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{b}");
    // Eintrag ins erste Thema, dann verschieben
    let (_, n) = app
        .admin(
            Method::POST,
            "/api/v1/notes",
            Some(json!({"title": "Erde", "body_md": "x"})),
        )
        .await;
    let nid = n["id"].as_str().unwrap();
    let aid = a["id"].as_str().unwrap();
    app.admin(
        Method::POST,
        "/api/v1/entries/assign",
        Some(json!({"items": [{"kind": "note", "id": nid}], "target": {"topic": aid}})),
    )
    .await;
    let (st, moved) = app
        .admin(
            Method::PATCH,
            &format!("/api/v1/topics/{aid}"),
            Some(json!({"field": "gaming"})),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{moved}");
    assert_eq!(moved["field"], "gaming");
    assert_eq!(moved["entries"], 1);
    let (_, d) = app
        .admin(Method::GET, &format!("/api/v1/entries/note/{nid}"), None)
        .await;
    assert_eq!(d["placement"]["field"], "gaming");
    // Umbenennen auf belegten Namen im Zielfeld
    let (st, _) = app
        .admin(
            Method::PATCH,
            &format!("/api/v1/topics/{aid}"),
            Some(json!({"field": "privat"})),
        )
        .await;
    assert_eq!(st, StatusCode::CONFLICT);
    // nicht leer → Löschen verweigert
    let (st, _) = app
        .admin(Method::DELETE, &format!("/api/v1/topics/{aid}"), None)
        .await;
    assert_eq!(st, StatusCode::CONFLICT);
    // zusammenlegen
    let bid = b["id"].as_str().unwrap();
    let (st, m) = app
        .admin(
            Method::POST,
            &format!("/api/v1/topics/{aid}/merge"),
            Some(json!({"into": bid})),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{m}");
    assert_eq!(m["entries"], 1);
    let (_, d) = app
        .admin(Method::GET, &format!("/api/v1/entries/note/{nid}"), None)
        .await;
    assert_eq!(d["placement"]["topic"]["id"], bid);
    assert_eq!(d["version"], 2); // nur die Zuordnung, Verschieben und Zusammenlegen ändern nichts
    let (st, _) = app
        .admin(Method::GET, &format!("/api/v1/topics/{aid}"), None)
        .await;
    assert!(st == StatusCode::NOT_FOUND || st == StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn save_entry_with_target_and_without() {
    let app = app();
    app.admin(Method::GET, "/api/v1/fields", None).await;
    let id = "019b4c00-0000-7000-8000-0000000000aa";
    let (st, e) = app
        .admin(
            Method::POST,
            "/api/v1/entries",
            Some(json!({"id": id, "text": "Gieskanne kaufen\nBlau.",
                "target": {"field": "projekte", "new_topic": "Garten"}})),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{e}");
    assert_eq!(e["title"], "Gieskanne kaufen");
    assert_eq!(e["placement"]["topic"]["name"], "Garten");
    let (_, d) = app
        .admin(Method::GET, &format!("/api/v1/entries/note/{id}"), None)
        .await;
    assert!(
        d["path"].as_str().unwrap().starts_with("Projekte/Garten/"),
        "{d}"
    );
    let (st, _) = app
        .admin(
            Method::POST,
            "/api/v1/entries",
            Some(json!({"id": id, "text": "x"})),
        )
        .await;
    assert_eq!(st, StatusCode::CONFLICT);
    // ohne Hinweis: gespeichert, nicht zugeordnet
    let (st, e) = app
        .admin(
            Method::POST,
            "/api/v1/entries",
            Some(json!({"text": "Irgendwas Unbestimmtes"})),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{e}");
    assert!(e["placement"].is_null());
}

#[tokio::test]
async fn purge_only_deleted_entries() {
    let app = app();
    let (_, n) = app
        .admin(
            Method::POST,
            "/api/v1/notes",
            Some(json!({"title": "Weg", "body_md": "geheim"})),
        )
        .await;
    let id = n["id"].as_str().unwrap();
    let uri = format!("/api/v1/entries/note/{id}?permanent=true");
    let (st, _) = app.admin(Method::DELETE, &uri, None).await;
    assert_eq!(st, StatusCode::CONFLICT); // noch nicht im Papierkorb
    let (st, _) = app
        .admin(Method::DELETE, &format!("/api/v1/entries/note/{id}"), None)
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    app.admin(Method::DELETE, &format!("/api/v1/notes/{id}"), None)
        .await;
    let (st, _) = app.admin(Method::DELETE, &uri, None).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = app
        .admin(Method::GET, &format!("/api/v1/entries/note/{id}"), None)
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (_, s) = app
        .admin(Method::GET, "/api/v1/search?q=geheim", None)
        .await;
    assert!(s.to_string().find("Weg").is_none(), "{s}");
}

#[tokio::test]
async fn unassigned_list_carries_suggestions() {
    let app = app();
    app.admin(Method::GET, "/api/v1/fields", None).await;
    app.admin(
        Method::POST,
        "/api/v1/rules",
        Some(json!({"words": ["router"], "target": {"field": "netzwerk"}})),
    )
    .await;
    app.admin(
        Method::POST,
        "/api/v1/notes",
        Some(json!({"title": "Router kaputt", "body_md": "defekt"})),
    )
    .await;
    let (_, l) = app
        .admin(Method::GET, "/api/v1/entries?unassigned=true", None)
        .await;
    let first = &l["items"][0];
    assert!(first["placement"].is_null(), "{l}");
    assert_eq!(first["suggestion"]["field"], "netzwerk", "{l}");
}
