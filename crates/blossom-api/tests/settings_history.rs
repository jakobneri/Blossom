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
    user: String,
    agent: String,
}

fn app() -> App {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let owner = svc.ensure_owner("owner@example.com").unwrap();
    let all = [Scope::NotesRead, Scope::NotesWrite, Scope::Admin];
    let user = svc
        .create_api_token(owner, "web", ClientKind::Web, &all)
        .unwrap()
        .1;
    let agent = svc
        .create_api_token(owner, "Helper", ClientKind::Agent, &all)
        .unwrap()
        .1;
    App {
        router: blossom_api::router(Arc::new(svc)),
        user,
        agent,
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

    async fn set(&self, token: &str, set: Value) {
        let (st, body) = self
            .call(
                Method::PATCH,
                "/settings",
                token,
                Some(json!({ "set": set })),
            )
            .await;
        assert_eq!(st, StatusCode::OK, "{body}");
    }

    async fn history(&self) -> Value {
        let (st, body) = self
            .call(Method::GET, "/settings/history", &self.user, None)
            .await;
        assert_eq!(st, StatusCode::OK, "{body}");
        body
    }
}

#[tokio::test]
async fn history_shows_author_and_old_and_new_values() {
    let a = app();
    a.set(&a.user, json!({ "graph.physics.gravity": 0.5 }))
        .await;
    a.set(&a.agent, json!({ "graph.physics.gravity": 0.7 }))
        .await;
    let h = a.history().await;
    let items = h["items"].as_array().unwrap();
    assert_eq!(h["total"], 2);
    assert_eq!(items[0]["version"], 2);
    assert_eq!(
        items[0]["author"],
        json!({ "kind": "agent", "name": "Helper" })
    );
    assert_eq!(items[0]["changes"][0]["old"], 0.5);
    assert_eq!(items[0]["changes"][0]["new"], 0.7);
    assert_eq!(items[1]["author"], json!({ "kind": "user", "name": null }));
    // Vom Standard weg: alter Wert null.
    assert_eq!(items[1]["changes"][0]["old"], Value::Null);
    assert_eq!(items[0]["undo_of"], Value::Null);
    assert_eq!(items[0]["truncated"], false);
}

#[tokio::test]
async fn agents_cannot_read_or_undo() {
    let a = app();
    a.set(&a.user, json!({ "graph.physics.gravity": 0.5 }))
        .await;
    let (st, _) = a
        .call(Method::GET, "/settings/history", &a.agent, None)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = a
        .call(Method::POST, "/settings/history/1/undo", &a.agent, None)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    // Nichts wurde zurückgenommen.
    let h = a.history().await;
    assert_eq!(h["total"], 1);
}

#[tokio::test]
async fn undo_restores_old_values_and_can_be_redone() {
    let a = app();
    a.set(&a.user, json!({ "graph.physics.gravity": 0.5 }))
        .await;
    a.set(&a.agent, json!({ "graph.physics.gravity": 0.7 }))
        .await;
    let (st, body) = a
        .call(Method::POST, "/settings/history/2/undo", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["version"], 3);
    assert_eq!(body["values"]["graph"]["physics"]["gravity"], 0.5);
    let h = a.history().await;
    let items = h["items"].as_array().unwrap();
    assert_eq!(items[0]["version"], 3);
    assert_eq!(items[0]["undo_of"], 2);
    assert_eq!(items[0]["author"]["kind"], "user");
    let v2 = items.iter().find(|i| i["version"] == 2).unwrap();
    assert_eq!(v2["undone_by"], 3);
    // Schon zurückgenommen: 409 ohne conflicting_keys.
    let (st, body) = a
        .call(Method::POST, "/settings/history/2/undo", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(body["error"], "conflict");
    assert!(body.get("conflicting_keys").is_none());
    // Wiederholen: den Undo zurücknehmen.
    let (st, body) = a
        .call(Method::POST, "/settings/history/3/undo", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["values"]["graph"]["physics"]["gravity"], 0.7);
    // Zurück auf Standard, wenn der alte Wert „nicht gesetzt“ war.
    let (st, body) = a
        .call(Method::POST, "/settings/history/1/undo", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::CONFLICT, "{body}");
}

#[tokio::test]
async fn undo_to_default_removes_the_key() {
    let a = app();
    a.set(&a.user, json!({ "graph.physics.gravity": 0.5 }))
        .await;
    let (st, body) = a
        .call(Method::POST, "/settings/history/1/undo", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["values"]["graph"]["physics"]["gravity"], 0.06);
    assert!(
        !body["toml"].as_str().unwrap().contains("\ngravity"),
        "{}",
        body["toml"]
    );
}

#[tokio::test]
async fn undo_with_changed_key_conflicts_and_changes_nothing() {
    let a = app();
    a.set(
        &a.user,
        json!({ "graph.physics.gravity": 0.5, "graph.physics.repulsion": 100.0 }),
    )
    .await;
    a.set(&a.agent, json!({ "graph.physics.gravity": 0.9 }))
        .await;
    let (st, body) = a
        .call(Method::POST, "/settings/history/1/undo", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"], "conflict");
    assert_eq!(body["current_version"], 2);
    assert_eq!(body["conflicting_keys"], json!(["graph.physics.gravity"]));
    let (_, s) = a.call(Method::GET, "/settings", &a.user, None).await;
    assert_eq!(s["version"], 2);
    let (st, _) = a
        .call(Method::POST, "/settings/history/99/undo", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn file_replace_is_compared_per_key_and_history_is_paged() {
    let a = app();
    for i in 0..5 {
        a.set(
            &a.user,
            json!({ "graph.physics.gravity": 0.1 * f64::from(i + 1) }),
        )
        .await;
    }
    let (st, body) = a
        .call(
            Method::PATCH,
            "/settings",
            &a.user,
            Some(json!({ "toml": "# nur Kommentar\n" })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let (st, page) = a
        .call(Method::GET, "/settings/history?limit=2", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(page["total"], 6);
    assert_eq!(page["items"][0]["version"], 6);
    assert_eq!(page["items"][0]["changes"][0]["new"], Value::Null);
    let cursor = page["next_cursor"].as_str().unwrap().to_owned();
    let (_, page2) = a
        .call(
            Method::GET,
            &format!("/settings/history?limit=2&cursor={cursor}"),
            &a.user,
            None,
        )
        .await;
    assert_eq!(page2["items"][0]["version"], 4);
}

#[tokio::test]
async fn undo_cannot_remove_a_field_that_holds_entries() {
    let a = app();
    let (st, n) = a
        .call(
            Method::POST,
            "/notes",
            &a.user,
            Some(json!({ "title": "Beet", "path": "Garten/beet.md" })),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED, "{n}");
    a.set(&a.user, json!({ "ui.fields": [{ "name": "Garten" }] }))
        .await;
    let (st, body) = a
        .call(Method::POST, "/settings/history/1/undo", &a.user, None)
        .await;
    assert_eq!(st, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"], "field_not_empty", "{body}");
}

#[tokio::test]
async fn redoing_an_undo_clears_undone_by_of_the_original() {
    let a = app();
    a.set(&a.user, json!({ "graph.physics.gravity": 0.5 }))
        .await;
    for v in [1, 2] {
        let (st, b) = a
            .call(
                Method::POST,
                &format!("/settings/history/{v}/undo"),
                &a.user,
                None,
            )
            .await;
        assert_eq!(st, StatusCode::OK, "{b}");
    }
    let h = a.history().await;
    let first = h["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["version"] == 1)
        .unwrap();
    assert_eq!(first["undone_by"], Value::Null, "{h}");
}
