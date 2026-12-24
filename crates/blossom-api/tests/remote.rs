//! Zwei echte Instanzen (A privat, B Team): A zeigt ein Team von B, ohne etwas zu kopieren.
//! B läuft auf einem lokalen Port, A im Prozess. Nie mit echten Daten.

use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use blossom_service::{
    RemoteConfig, Service, Store,
    domain::{Id, Scope},
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[derive(Default)]
struct Client {
    cookie: Option<String>,
    csrf: Option<String>,
    bearer: Option<String>,
}

#[derive(Clone)]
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
        if let Some(b) = &who.bearer {
            req = req.header(header::AUTHORIZATION, format!("Bearer {b}"));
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
            who.cookie = Some(set.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        let bytes = to_bytes(res.into_body(), 4 * 1024 * 1024).await.unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if let Some(csrf) = json.get("csrf_token").and_then(Value::as_str) {
            who.csrf = Some(csrf.to_owned());
        }
        (status, json)
    }
}

async fn setup(srv: &Server, svc: &Service, email: &str) -> Client {
    let token = svc.begin_setup().unwrap().expect("fresh instance");
    let mut c = Client::default();
    let (status, _) = srv
        .call(
            &mut c,
            Method::POST,
            "/api/v1/setup",
            None,
            Some(json!({"token": token, "methods": ["local"], "email": email, "password": "secret-pass-123"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    c
}

fn instance(remote: Option<RemoteConfig>) -> (Server, Arc<Service>) {
    let mut svc = Service::new(Store::open_in_memory().unwrap());
    if let Some(r) = remote {
        svc = svc.with_remote(r);
    }
    let svc = Arc::new(svc);
    (
        Server {
            router: blossom_api::router(Arc::clone(&svc)),
        },
        svc,
    )
}

#[tokio::test]
async fn private_instance_shows_a_team_of_another_instance() {
    // Instanz B (Team) auf einem lokalen Port.
    let (b, b_svc) = instance(None);
    let mut alice = setup(&b, &b_svc, "alice@team.example").await;
    let (_, team) = b
        .call(
            &mut alice,
            Method::POST,
            "/api/v1/workspaces",
            None,
            Some(json!({"name": "Einkauf"})),
        )
        .await;
    let slug = team["slug"].as_str().unwrap().to_owned();
    let (_, me) = b
        .call(&mut alice, Method::GET, "/api/v1/session", None, None)
        .await;
    let alice_id: Id = me["user_id"].as_str().unwrap().parse().unwrap();
    let (client, token) = b_svc
        .create_api_token(
            alice_id,
            "Verbindung",
            blossom_service::ClientKind::Web,
            &[Scope::NotesRead, Scope::NotesWrite],
        )
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let b_url = format!("http://{}", listener.local_addr().unwrap());
    let b_router = b.router.clone();
    tokio::spawn(async move { axum::serve(listener, b_router).await.unwrap() });

    // Instanz A (privat). Im Betrieb gilt: nur https und nur öffentliche Adressen.
    let (strict, strict_svc) = instance(Some(RemoteConfig::new([1; 32])));
    let mut mallory = setup(&strict, &strict_svc, "m@private.example").await;
    for url in [
        b_url.as_str(),
        "https://127.0.0.1",
        "https://localhost",
        "https://169.254.169.254",
        "https://10.0.0.5:8443",
        "https://[::1]",
        "https://user:pw@example.com",
        "https://example.com/path",
    ] {
        let (status, _) = strict
            .call(
                &mut mallory,
                Method::POST,
                "/api/v1/remote-instances",
                None,
                Some(json!({"name": "x", "url": url, "token": token})),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{url}");
    }

    let (a, a_svc) = instance(Some(RemoteConfig::new([2; 32]).allow_local_for_tests()));
    let mut carol = setup(&a, &a_svc, "carol@private.example").await;

    // Falscher Token wird beim Verbinden abgelehnt.
    let (status, _) = a
        .call(
            &mut carol,
            Method::POST,
            "/api/v1/remote-instances",
            None,
            Some(json!({"name": "Firma", "url": b_url, "token": "blsm_falsch"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, linked) = a
        .call(
            &mut carol,
            Method::POST,
            "/api/v1/remote-instances",
            None,
            Some(json!({"name": "Firma", "url": b_url, "token": token})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{linked}");
    assert!(
        !linked.to_string().contains(&token),
        "token must not come back"
    );
    assert_eq!(linked["teams"][0]["name"], "Einkauf");
    let rid = linked["id"].as_str().unwrap().to_owned();
    let target = format!("remote:{rid}/{slug}");

    // Doppelt verbinden geht nicht.
    let (status, _) = a
        .call(
            &mut carol,
            Method::POST,
            "/api/v1/remote-instances",
            None,
            Some(json!({"name": "Nochmal", "url": b_url, "token": token})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Schreiben über A landet im Team von B und nur dort.
    let (status, note) = a
        .call(
            &mut carol,
            Method::POST,
            "/api/v1/notes",
            Some(&target),
            Some(json!({"path": "Lieferanten/Mueller.md", "title": "Mueller", "body_md": "Rahmenvertrag"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{note}");
    let (_, on_b) = b
        .call(&mut alice, Method::GET, "/api/v1/notes", Some(&slug), None)
        .await;
    assert_eq!(on_b.as_array().unwrap().len(), 1);
    let (_, local) = a
        .call(&mut carol, Method::GET, "/api/v1/notes", None, None)
        .await;
    assert!(
        local.as_array().unwrap().is_empty(),
        "nothing is copied to A"
    );
    let (status, via) = a
        .call(
            &mut carol,
            Method::GET,
            "/api/v1/notes",
            Some(&target),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(via[0]["title"], "Mueller");

    // Fehler der anderen Seite kommen durch (Pfad belegt: 409), ohne Änderung.
    let (status, _) = a
        .call(
            &mut carol,
            Method::POST,
            "/api/v1/notes",
            Some(&target),
            Some(json!({"path": "Lieferanten/Mueller.md", "title": "Doppelt", "body_md": ""})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Nur Inhalte: nie Einstellungen, Clients, Import, Konto.
    for path in [
        "/api/v1/settings",
        "/api/v1/clients",
        "/api/v1/workspaces",
        "/api/v1/import",
        "/api/v1/audit",
    ] {
        let (status, _) = a
            .call(&mut carol, Method::GET, path, Some(&target), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }

    // Ohne Anmeldung, mit Cookie ohne CSRF-Token und als Agent geht nichts durch.
    let (status, _) = a
        .call(
            &mut Client::default(),
            Method::GET,
            "/api/v1/notes",
            Some(&target),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let mut no_csrf = Client {
        cookie: carol.cookie.clone(),
        ..Client::default()
    };
    let (status, _) = a
        .call(
            &mut no_csrf,
            Method::POST,
            "/api/v1/notes",
            Some(&target),
            Some(json!({"title": "x"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, carol_me) = a
        .call(&mut carol, Method::GET, "/api/v1/session", None, None)
        .await;
    let carol_id: Id = carol_me["user_id"].as_str().unwrap().parse().unwrap();
    let (_, agent_token) = a_svc
        .create_api_token(
            carol_id,
            "Claude",
            blossom_service::ClientKind::Agent,
            &[Scope::NotesRead, Scope::NotesWrite],
        )
        .unwrap();
    let mut agent = Client {
        bearer: Some(agent_token),
        ..Client::default()
    };
    let (status, _) = a
        .call(
            &mut agent,
            Method::GET,
            "/api/v1/notes",
            Some(&target),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = a
        .call(
            &mut agent,
            Method::GET,
            "/api/v1/remote-instances",
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Eine fremde Verbindungs-ID oder ein ungültiger Team-Name ist 404 bzw. 422.
    let (status, _) = a
        .call(
            &mut carol,
            Method::GET,
            "/api/v1/notes",
            Some(&format!("remote:{}/{slug}", Id::new())),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = a
        .call(
            &mut carol,
            Method::GET,
            "/api/v1/notes",
            Some(&format!("remote:{rid}/a b")),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Widerruft B den Token, meldet A „andere Seite lehnt ab“ (502), nicht 401.
    let (status, _) = b
        .call(
            &mut alice,
            Method::DELETE,
            &format!("/api/v1/clients/{}", client.id),
            None,
            None,
        )
        .await;
    assert!(status.is_success(), "{status}");
    let (status, body) = a
        .call(
            &mut carol,
            Method::GET,
            "/api/v1/notes",
            Some(&target),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");

    // Trennen auf A: danach ist die Verbindung weg.
    let (status, _) = a
        .call(
            &mut carol,
            Method::DELETE,
            &format!("/api/v1/remote-instances/{rid}"),
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = a
        .call(
            &mut carol,
            Method::GET,
            "/api/v1/notes",
            Some(&target),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, list) = a
        .call(
            &mut carol,
            Method::GET,
            "/api/v1/remote-instances",
            None,
            None,
        )
        .await;
    assert!(list.as_array().unwrap().is_empty());
}
