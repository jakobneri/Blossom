//! Verknüpfte Konten (ADR 0030): Mitglied im Team, aber ohne persönlichen Workspace auf diesem Server.

use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use blossom_service::{Service, Store};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Client {
    cookie: Option<String>,
    csrf: Option<String>,
}

impl Client {
    fn anon() -> Self {
        Self {
            cookie: None,
            csrf: None,
        }
    }
}

struct Server {
    router: Router,
}

impl Server {
    async fn call(
        &self,
        who: &mut Client,
        method: Method,
        uri: &str,
        workspace: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(c) = &who.cookie {
            req = req.header(header::COOKIE, c);
        }
        if let Some(c) = &who.csrf {
            req = req.header("x-csrf-token", c);
        }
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
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        if let Some(set) = res.headers().get(header::SET_COOKIE) {
            let pair = set.to_str().unwrap().split(';').next().unwrap().to_owned();
            who.cookie = Some(pair);
        }
        let bytes = to_bytes(res.into_body(), 4 * 1024 * 1024).await.unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if let Some(csrf) = json.get("csrf_token").and_then(Value::as_str) {
            who.csrf = Some(csrf.to_owned());
        }
        (status, json)
    }
}

fn server() -> (Server, String) {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let token = svc
        .begin_setup()
        .unwrap()
        .expect("fresh instance needs setup");
    let svc = Arc::new(svc);
    (
        Server {
            router: blossom_api::router(svc),
        },
        token,
    )
}

#[tokio::test]
async fn linked_account_has_membership_but_no_personal_workspace() {
    let (srv, setup_token) = server();
    let mut alice = Client::anon();
    let (status, me) = srv
        .call(
            &mut alice,
            Method::POST,
            "/api/v1/setup",
            None,
            Some(json!({"token": setup_token, "methods": ["local"], "email": "alice@example.com", "password": "alice-secret-1"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let alice_personal = me["user_id"].as_str().unwrap().to_owned();
    let (_, team) = srv
        .call(
            &mut alice,
            Method::POST,
            "/api/v1/workspaces",
            None,
            Some(json!({"name": "Einkauf"})),
        )
        .await;
    let (tid, slug) = (
        team["id"].as_str().unwrap().to_owned(),
        team["slug"].as_str().unwrap().to_owned(),
    );

    // Linked-Einladung: Vorschau sagt es, das Konto bekommt keinen persönlichen Bereich.
    let (_, inv) = srv
        .call(
            &mut alice,
            Method::POST,
            &format!("/api/v1/workspaces/{tid}/invites"),
            None,
            Some(json!({"role": "member", "linked": true})),
        )
        .await;
    let token = inv["token"].as_str().unwrap().to_owned();
    let mut bob = Client::anon();
    let (_, prev) = srv
        .call(
            &mut bob,
            Method::GET,
            &format!("/api/v1/invites/{token}"),
            None,
            None,
        )
        .await;
    assert_eq!(prev["linked"], true);
    let (status, _) = srv
        .call(
            &mut bob,
            Method::POST,
            &format!("/api/v1/invites/{token}/signup"),
            None,
            Some(json!({"email": "bob@example.com", "password": "bob-secret-123"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (_, list) = srv
        .call(&mut bob, Method::GET, "/api/v1/workspaces", None, None)
        .await;
    let kinds: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        kinds,
        ["team"],
        "no personal workspace for a linked account"
    );

    // Ohne Team-Angabe gibt es nichts zu sehen oder zu schreiben.
    for (method, uri, body) in [
        (Method::GET, "/api/v1/notes", None),
        (Method::GET, "/api/v1/fields", None),
        (
            Method::POST,
            "/api/v1/notes",
            Some(json!({"title": "privat"})),
        ),
    ] {
        let (status, _) = srv.call(&mut bob, method, uri, None, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    // Mit dem Team geht es, und Alices persönlicher Workspace bleibt unerreichbar.
    let (status, _) = srv
        .call(
            &mut bob,
            Method::POST,
            "/api/v1/notes",
            Some(&slug),
            Some(json!({"title": "Angebot"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, notes) = srv
        .call(&mut bob, Method::GET, "/api/v1/notes", Some(&slug), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(notes.as_array().unwrap().len(), 1);
    let (status, _) = srv
        .call(
            &mut bob,
            Method::GET,
            "/api/v1/notes",
            Some(&alice_personal),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Eine normale Einladung legt weiter ein Konto mit persönlichem Bereich an.
    let (_, inv) = srv
        .call(
            &mut alice,
            Method::POST,
            &format!("/api/v1/workspaces/{tid}/invites"),
            None,
            Some(json!({"role": "member"})),
        )
        .await;
    let token = inv["token"].as_str().unwrap().to_owned();
    let mut carol = Client::anon();
    let (_, prev) = srv
        .call(
            &mut carol,
            Method::GET,
            &format!("/api/v1/invites/{token}"),
            None,
            None,
        )
        .await;
    assert_eq!(prev["linked"], false);
    srv.call(
        &mut carol,
        Method::POST,
        &format!("/api/v1/invites/{token}/signup"),
        None,
        Some(json!({"email": "carol@example.com", "password": "carol-secret-1"})),
    )
    .await;
    let (_, list) = srv
        .call(&mut carol, Method::GET, "/api/v1/workspaces", None, None)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 2);
    let (status, _) = srv
        .call(&mut carol, Method::GET, "/api/v1/notes", None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    // Alice (ohne verknüpftes Konto) ist unberührt.
    let (status, _) = srv
        .call(&mut alice, Method::GET, "/api/v1/notes", None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
}
