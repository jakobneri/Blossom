//! Threads über HTTP (ADR 0031): Smoke-Test der Endpunkte und die Sperre eines Agenten mit offenem Ruf.

use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use blossom_service::{ClientKind, Service, Store, domain::Scope};
use serde_json::{Value, json};
use tower::ServiceExt;

const ALL: [Scope; 5] = [
    Scope::NotesRead,
    Scope::NotesWrite,
    Scope::KnowledgeRead,
    Scope::KnowledgeWrite,
    Scope::Admin,
];

async fn call(
    router: &Router,
    method: Method,
    uri: &str,
    token: &str,
    workspace: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(format!("/api/v1{uri}"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"));
    if let Some(w) = workspace {
        req = req.header("x-workspace", w);
    }
    let req = match body {
        Some(b) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = router.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn an_agent_with_an_open_call_loses_the_personal_workspace_over_rest() {
    let svc = Arc::new(Service::new(Store::open_in_memory().unwrap()));
    let owner = svc.ensure_owner("owner@example.com").unwrap();
    let (_, user) = svc
        .create_api_token(owner, "web", ClientKind::Web, &ALL)
        .unwrap();
    let (client, agent) = svc
        .create_api_token(owner, "Helper", ClientKind::Agent, &ALL)
        .unwrap();
    let router = blossom_api::router(svc.clone());
    let user_actor = svc.authenticate(&user).unwrap();
    let team = svc.create_team(&user_actor, "Labor").unwrap();
    svc.set_client_workspaces(&user_actor, client.id, &[team.id])
        .unwrap();

    // Ohne Ruf liest der Agent Persönliches und das Team.
    let (st, _) = call(&router, Method::GET, "/notes", &agent, None, None).await;
    assert_eq!(st, StatusCode::OK);
    let (st, _) = call(
        &router,
        Method::GET,
        "/notes",
        &agent,
        Some(&team.slug),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Der Nutzer legt über REST einen Thread an und ruft den eigenen Agenten.
    let (st, d) = call(
        &router,
        Method::POST,
        "/threads",
        &user,
        Some(&team.slug),
        Some(json!({"title": "Auftrag", "body_md": "Bitte antworten", "call": [client.id]})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{d}");
    assert_eq!(d["calls"][0]["status"], "approved");
    let thread = d["thread"]["id"].as_str().unwrap().to_owned();
    let (st, list) = call(
        &router,
        Method::GET,
        "/threads",
        &user,
        Some(&team.slug),
        None,
    )
    .await;
    assert_eq!(
        (st, list.as_array().map(Vec::len)),
        (StatusCode::OK, Some(1))
    );

    // Mit offenem Ruf: ohne Header kein Persönliches, mit Header nur das Team des Rufs.
    let (st, _) = call(&router, Method::GET, "/notes", &agent, None, None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = call(&router, Method::GET, "/search?q=x", &agent, None, None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = call(
        &router,
        Method::GET,
        "/notes",
        &agent,
        Some(&team.slug),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    // Der Nutzer ist davon nicht betroffen.
    let (st, _) = call(&router, Method::GET, "/notes", &user, None, None).await;
    assert_eq!(st, StatusCode::OK);

    // Antwort über REST, danach ist der Agent wieder frei.
    let (st, m) = call(
        &router,
        Method::POST,
        &format!("/threads/{thread}/messages"),
        &agent,
        Some(&team.slug),
        Some(json!({"body_md": "Erledigt"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{m}");
    assert_eq!(m["author"]["kind"], "agent");
    let (st, _) = call(&router, Method::GET, "/notes", &agent, None, None).await;
    assert_eq!(st, StatusCode::OK);
}
