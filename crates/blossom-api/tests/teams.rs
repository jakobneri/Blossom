//! Ende-zu-Ende über HTTP mit echten Sessions: Setup, Team, Einladungslink, zweites Konto.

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
async fn team_with_invite_link_and_two_accounts() {
    let (srv, setup_token) = server();
    let mut alice = Client::anon();
    let (status, _) = srv
        .call(
            &mut alice,
            Method::POST,
            "/api/v1/setup",
            None,
            Some(json!({"token": setup_token, "methods": ["local"], "email": "alice@example.com", "password": "alice-secret-1"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Team anlegen und Einladungslink für ein Mitglied erzeugen.
    let (status, team) = srv
        .call(
            &mut alice,
            Method::POST,
            "/api/v1/workspaces",
            None,
            Some(json!({"name": "Einkauf"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let tid = team["id"].as_str().unwrap().to_owned();
    let (status, inv) = srv
        .call(
            &mut alice,
            Method::POST,
            &format!("/api/v1/workspaces/{tid}/invites"),
            None,
            Some(json!({"role": "member", "email": "bob@example.com"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let token = inv["token"].as_str().unwrap().to_owned();

    // Vorschau ist öffentlich; falscher Token ist 404.
    let mut bob = Client::anon();
    let (status, prev) = srv
        .call(
            &mut bob,
            Method::GET,
            &format!("/api/v1/invites/{token}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(prev["workspace_name"], "Einkauf");
    assert_eq!(prev["role"], "member");
    assert_eq!(prev["email"], "bob@example.com");
    assert_eq!(prev["signup_allowed"], true);
    let (status, _) = srv
        .call(&mut bob, Method::GET, "/api/v1/invites/falsch", None, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Falsche E-Mail und zu kurzes Passwort werden abgelehnt.
    let signup = |email: &str, pw: &str| json!({"email": email, "password": pw, "name": "Bob"});
    let (status, _) = srv
        .call(
            &mut bob,
            Method::POST,
            &format!("/api/v1/invites/{token}/signup"),
            None,
            Some(signup("eve@example.com", "bob-secret-123")),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = srv
        .call(
            &mut bob,
            Method::POST,
            &format!("/api/v1/invites/{token}/signup"),
            None,
            Some(signup("bob@example.com", "kurz")),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Beitritt ohne Konto: Konto entsteht, Bob ist angemeldet.
    let (status, me) = srv
        .call(
            &mut bob,
            Method::POST,
            &format!("/api/v1/invites/{token}/signup"),
            None,
            Some(signup("bob@example.com", "bob-secret-123")),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["email"], "bob@example.com");
    assert_eq!(me["role"], "user");
    // Der Link ist einmalig.
    let (status, _) = srv
        .call(
            &mut Client::anon(),
            Method::GET,
            &format!("/api/v1/invites/{token}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Bob sieht persönlichen Workspace und Team; Teams anlegen darf er nicht.
    let (_, list) = srv
        .call(&mut bob, Method::GET, "/api/v1/workspaces", None, None)
        .await;
    let kinds: Vec<_> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds.len(), 2);
    assert!(kinds.contains(&"personal") && kinds.contains(&"team"));
    let (status, _) = srv
        .call(
            &mut bob,
            Method::POST,
            "/api/v1/workspaces",
            None,
            Some(json!({"name": "Bobs"})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Beide schreiben im Team, jeder zusätzlich privat; nichts läuft über.
    let note = |t: &str| json!({"title": t, "body_md": t});
    for (who, title) in [(&mut alice, "Alice im Team"), (&mut bob, "Bob im Team")] {
        let (status, _) = srv
            .call(
                who,
                Method::POST,
                "/api/v1/notes",
                Some("einkauf"),
                Some(note(title)),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, _) = srv
        .call(
            &mut bob,
            Method::POST,
            "/api/v1/notes",
            None,
            Some(note("Bob privat")),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    let titles = |v: &Value| -> Vec<String> {
        let mut t: Vec<_> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["title"].as_str().unwrap().to_owned())
            .collect();
        t.sort();
        t
    };
    let (_, team_notes) = srv
        .call(
            &mut alice,
            Method::GET,
            "/api/v1/notes",
            Some("einkauf"),
            None,
        )
        .await;
    assert_eq!(titles(&team_notes), ["Alice im Team", "Bob im Team"]);
    let (_, alice_own) = srv
        .call(&mut alice, Method::GET, "/api/v1/notes", None, None)
        .await;
    assert!(
        alice_own.as_array().unwrap().is_empty(),
        "Alice sieht Bobs private Notiz nicht"
    );
    let (_, bob_own) = srv
        .call(&mut bob, Method::GET, "/api/v1/notes", None, None)
        .await;
    assert_eq!(titles(&bob_own), ["Bob privat"]);

    // Ein Fremder ohne Mitgliedschaft bekommt 404 auf das Team.
    let mut eve = Client::anon();
    let (status, _) = srv
        .call(
            &mut eve,
            Method::GET,
            "/api/v1/notes",
            Some("einkauf"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Bob (Mitglied) darf weder einladen noch Mitglieder verwalten.
    let (status, _) = srv
        .call(
            &mut bob,
            Method::POST,
            &format!("/api/v1/workspaces/{tid}/invites"),
            None,
            Some(json!({"role": "guest"})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Zweiter Link für ein bestehendes Konto: nur mit passender E-Mail annehmbar.
    let (_, inv2) = srv
        .call(
            &mut alice,
            Method::POST,
            "/api/v1/workspaces",
            None,
            Some(json!({"name": "Vertrieb"})),
        )
        .await;
    let vid = inv2["id"].as_str().unwrap().to_owned();
    let (_, link) = srv
        .call(
            &mut alice,
            Method::POST,
            &format!("/api/v1/workspaces/{vid}/invites"),
            None,
            Some(json!({"role": "guest", "email": "alice@example.com"})),
        )
        .await;
    let t2 = link["token"].as_str().unwrap().to_owned();
    let (status, _) = srv
        .call(
            &mut bob,
            Method::POST,
            &format!("/api/v1/invites/{t2}/accept"),
            None,
            None,
        )
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "falsches Konto darf den Link nicht einlösen"
    );
    // Widerruf: Admin kann Einladungen listen und löschen.
    let (_, open) = srv
        .call(
            &mut alice,
            Method::GET,
            &format!("/api/v1/workspaces/{vid}/invites"),
            None,
            None,
        )
        .await;
    assert_eq!(open.as_array().unwrap().len(), 1);
    let inv_id = open[0]["id"].as_str().unwrap().to_owned();
    let (status, _) = srv
        .call(
            &mut alice,
            Method::DELETE,
            &format!("/api/v1/workspaces/{vid}/invites/{inv_id}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = srv
        .call(
            &mut alice,
            Method::POST,
            &format!("/api/v1/invites/{t2}/accept"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn share_a_private_draft_into_the_team() {
    let (srv, setup_token) = server();
    let mut alice = Client::anon();
    let (_, me) = srv
        .call(
            &mut alice,
            Method::POST,
            "/api/v1/setup",
            None,
            Some(json!({"token": setup_token, "methods": ["local"], "email": "alice@example.com", "password": "alice-secret-1"})),
        )
        .await;
    let personal = me["user_id"].as_str().unwrap().to_owned();
    srv.call(
        &mut alice,
        Method::POST,
        "/api/v1/workspaces",
        None,
        Some(json!({"name": "Redaktion"})),
    )
    .await;

    let (_, note) = srv
        .call(
            &mut alice,
            Method::POST,
            "/api/v1/notes",
            None,
            Some(json!({"title": "Entwurf", "body_md": "privat"})),
        )
        .await;
    let id = note["id"].as_str().unwrap();
    let (status, shared) = srv
        .call(
            &mut alice,
            Method::POST,
            &format!("/api/v1/workspaces/{personal}/share"),
            None,
            Some(json!({"to": "redaktion", "kind": "note", "id": id})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{shared}");
    let (_, team_notes) = srv
        .call(
            &mut alice,
            Method::GET,
            "/api/v1/notes",
            Some("redaktion"),
            None,
        )
        .await;
    assert_eq!(team_notes.as_array().unwrap().len(), 1);
    assert_eq!(team_notes[0]["title"], "Entwurf");
    // Das Original bleibt bei einer Kopie.
    let (_, own) = srv
        .call(&mut alice, Method::GET, "/api/v1/notes", None, None)
        .await;
    assert_eq!(own.as_array().unwrap().len(), 1);
}
