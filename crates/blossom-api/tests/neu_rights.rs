use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use blossom_service::{ClientKind, Service, Store, domain::Scope};
use serde_json::{Value, json};
use tower::ServiceExt;

#[allow(dead_code)] // Gemeinsamer Aufbau mit rights.rs, nicht jedes Feld wird hier gebraucht
struct App {
    svc: Arc<Service>,
    router: Router,
    owner: blossom_service::domain::Id,
    user: String,
    agent: String,
    agent_id: String,
}

const ALL: [Scope; 5] = [
    Scope::NotesRead,
    Scope::NotesWrite,
    Scope::KnowledgeRead,
    Scope::KnowledgeWrite,
    Scope::Admin,
];

fn app() -> App {
    let svc = Arc::new(Service::new(Store::open_in_memory().unwrap()));
    let owner = svc.ensure_owner("owner@example.com").unwrap();
    svc.use_start_fields(owner).unwrap();
    let user = svc
        .create_api_token(owner, "web", ClientKind::Web, &ALL)
        .unwrap()
        .1;
    let (client, agent) = svc
        .create_api_token(owner, "Helper", ClientKind::Agent, &ALL)
        .unwrap();
    App {
        router: blossom_api::router(svc.clone()),
        svc,
        owner,
        user,
        agent,
        agent_id: client.id.to_string(),
    }
}

impl App {
    async fn call(
        &self,
        method: Method,
        uri: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(method)
            .uri(format!("/api/v1{uri}"))
            .header(header::AUTHORIZATION, format!("Bearer {token}"));
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn note(&self, title: &str) -> Value {
        let (st, n) = self
            .call(
                Method::POST,
                "/notes",
                &self.user,
                Some(json!({ "title": title, "body_md": "text" })),
            )
            .await;
        assert_eq!(st, StatusCode::CREATED, "{n}");
        n
    }

    async fn rights(&self, body: Value) -> Value {
        let (st, r) = self
            .call(
                Method::PUT,
                &format!("/clients/{}/rights", self.agent_id),
                &self.user,
                Some(body),
            )
            .await;
        assert_eq!(st, StatusCode::OK, "{r}");
        r
    }
}

#[tokio::test]
async fn locks_and_rights_cover_the_new_entry_routes() {
    let a = app();
    a.call(Method::GET, "/fields", &a.user, None).await;
    let n = a.note("Wichtig").await;
    let id = n["id"].as_str().unwrap().to_owned();
    let (st, t) = a
        .call(
            Method::POST,
            "/topics",
            &a.agent,
            Some(json!({"name": "Offen", "field": "projekte"})),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{t}");
    let tid = t["id"].as_str().unwrap().to_owned();
    // Nutzer legt den Eintrag in das Thema und sperrt ihn.
    let (st, _) = a
        .call(
            Method::POST,
            "/entries/assign",
            &a.user,
            Some(json!({"items": [{"kind": "note", "id": id}], "target": {"topic": tid}})),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = a
        .call(
            Method::POST,
            &format!("/entries/note/{id}/lock"),
            &a.user,
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    let (_, d) = a
        .call(Method::GET, &format!("/entries/note/{id}"), &a.user, None)
        .await;
    assert_eq!(d["locked"], true);
    // Agent: Zuordnen, Thema verschieben und zusammenlegen gehen nicht (423, nichts ändert sich).
    let (st, b) = a
        .call(
            Method::POST,
            "/entries/assign",
            &a.agent,
            Some(json!({"items": [{"kind": "note", "id": id}], "target": {"field": "gaming"}})),
        )
        .await;
    assert_eq!(st, StatusCode::LOCKED, "{b}");
    let (st, _) = a
        .call(
            Method::PATCH,
            &format!("/topics/{tid}"),
            &a.agent,
            Some(json!({"field": "gaming"})),
        )
        .await;
    assert_eq!(st, StatusCode::LOCKED);
    let (_, other) = a
        .call(
            Method::POST,
            "/topics",
            &a.user,
            Some(json!({"name": "Ziel", "field": "projekte"})),
        )
        .await;
    let (st, _) = a
        .call(
            Method::POST,
            &format!("/topics/{tid}/merge"),
            &a.agent,
            Some(json!({"into": other["id"]})),
        )
        .await;
    assert_eq!(st, StatusCode::LOCKED);
    // Umbenennen ändert keinen Eintrag und ist erlaubt.
    let (st, _) = a
        .call(
            Method::PATCH,
            &format!("/topics/{tid}"),
            &a.agent,
            Some(json!({"name": "Offener"})),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    // Der Nutzer ist nie gesperrt.
    let (st, _) = a
        .call(
            Method::POST,
            &format!("/topics/{tid}/merge"),
            &a.user,
            Some(json!({"into": other["id"]})),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn missing_rights_block_the_new_routes() {
    let a = app();
    a.call(Method::GET, "/fields", &a.user, None).await;
    let n = a.note("Frei").await;
    let id = n["id"].as_str().unwrap().to_owned();
    a.rights(json!({"delete": false})).await;
    // Endgültig löschen und Thema löschen brauchen `delete`; Agenten dürfen ersteres nie.
    let (st, _) = a
        .call(
            Method::DELETE,
            &format!("/entries/note/{id}?permanent=true"),
            &a.agent,
            None,
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (_, t) = a
        .call(
            Method::POST,
            "/topics",
            &a.agent,
            Some(json!({"name": "Leer", "field": "projekte"})),
        )
        .await;
    let (st, b) = a
        .call(
            Method::DELETE,
            &format!("/topics/{}", t["id"].as_str().unwrap()),
            &a.agent,
            None,
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{b}");
    assert_eq!(b["error"], "right_missing");
    a.rights(json!({"save": false})).await;
    let (st, b) = a
        .call(
            Method::POST,
            "/entries",
            &a.agent,
            Some(json!({"text": "Neu"})),
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "{b}");
    a.rights(json!({"read": false})).await;
    for uri in ["/entries", "/fields"] {
        let (st, _) = a.call(Method::GET, uri, &a.agent, None).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{uri}");
    }
    let (st, _) = a
        .call(
            Method::POST,
            "/entries/suggest",
            &a.agent,
            Some(json!({"text": "x"})),
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}
