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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agent_grant_uses_its_own_token_and_stays_inside_its_team() {
    use blossom_service::{AgentCall, ClientKind, Error};

    // B: Team „Einkauf“ und ein zweites „Lager“, ein Nutzer-Token und ein Agent-Token.
    let (b, b_svc) = instance(None);
    let mut alice = setup(&b, &b_svc, "alice@team.example").await;
    let mut slugs = Vec::new();
    let mut ids = Vec::new();
    for name in ["Einkauf", "Lager"] {
        let (_, t) = b
            .call(
                &mut alice,
                Method::POST,
                "/api/v1/workspaces",
                None,
                Some(json!({"name": name})),
            )
            .await;
        slugs.push(t["slug"].as_str().unwrap().to_owned());
        ids.push(t["id"].as_str().unwrap().to_owned());
    }
    let (_, me) = b
        .call(&mut alice, Method::GET, "/api/v1/session", None, None)
        .await;
    let alice_id: Id = me["user_id"].as_str().unwrap().parse().unwrap();
    let scopes = [Scope::NotesRead, Scope::NotesWrite];
    let (_, user_token) = b_svc
        .create_api_token(alice_id, "Verbindung", ClientKind::Web, &scopes)
        .unwrap();
    let (b_agent, b_agent_token) = b_svc
        .create_api_token(alice_id, "Claude", ClientKind::Agent, &scopes)
        .unwrap();
    // Der Agent darf bei B nur „Einkauf“ sehen.
    let (status, _) = b
        .call(
            &mut alice,
            Method::PUT,
            &format!("/api/v1/clients/{}/workspaces", b_agent.id),
            None,
            Some(json!({"workspaces": [ids[0]]})),
        )
        .await;
    assert!(status.is_success(), "{status}");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let b_url = format!("http://{}", listener.local_addr().unwrap());
    let b_router = b.router.clone();
    tokio::spawn(async move { axum::serve(listener, b_router).await.unwrap() });

    // A: Verbindung mit dem Nutzer-Token, ein lokaler Agent.
    let (a, a_svc) = instance(Some(RemoteConfig::new([3; 32]).allow_local_for_tests()));
    let mut carol = setup(&a, &a_svc, "carol@private.example").await;
    let (_, linked) = a
        .call(
            &mut carol,
            Method::POST,
            "/api/v1/remote-instances",
            None,
            Some(json!({"name": "Firma", "url": b_url, "token": user_token})),
        )
        .await;
    let rid: Id = linked["id"].as_str().unwrap().parse().unwrap();
    let (_, carol_me) = a
        .call(&mut carol, Method::GET, "/api/v1/session", None, None)
        .await;
    let carol_id: Id = carol_me["user_id"].as_str().unwrap().parse().unwrap();
    let (a_agent, a_agent_token) = a_svc
        .create_api_token(carol_id, "Claude", ClientKind::Agent, &scopes)
        .unwrap();
    let agent = a_svc.authenticate(&a_agent_token).unwrap();
    let grant_uri = format!("/api/v1/clients/{}/remote-grants/{rid}", a_agent.id);
    let target = format!("remote:{rid}/{}", slugs[0]);
    let search = || AgentCall::Search {
        query: "Rahmenvertrag".into(),
        limit: None,
    };

    // Ohne Freigabe: 404.
    assert!(matches!(
        a_svc.agent_remote_call(&agent, &target, search()),
        Err(Error::NotFound)
    ));
    assert!(a_svc.agent_remote_workspaces(&agent).unwrap().is_empty());

    // Der Nutzer-Token wird als Agent-Token abgelehnt, ein fremdes Team auch.
    let (status, _) = a
        .call(
            &mut carol,
            Method::PUT,
            &grant_uri,
            None,
            Some(json!({"workspace": slugs[0], "token": user_token})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = a
        .call(
            &mut carol,
            Method::PUT,
            &grant_uri,
            None,
            Some(json!({"workspace": slugs[1], "token": b_agent_token})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // Ein Agent darf sich nicht selbst freigeben.
    let mut as_agent = Client {
        bearer: Some(a_agent_token.clone()),
        ..Client::default()
    };
    let (status, _) = a
        .call(
            &mut as_agent,
            Method::PUT,
            &grant_uri,
            None,
            Some(json!({"workspace": slugs[0], "token": b_agent_token})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Freigabe mit dem Agent-Token.
    let (status, g) = a
        .call(
            &mut carol,
            Method::PUT,
            &grant_uri,
            None,
            Some(json!({"workspace": slugs[0], "token": b_agent_token})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{g}");
    let listed = serde_json::to_string(&a_svc.agent_remote_workspaces(&agent).unwrap()).unwrap();
    assert!(listed.contains(&target));
    assert!(
        !listed.contains(&b_url) && !listed.contains(&b_agent_token),
        "no address or token: {listed}"
    );

    // Schreiben und Lesen im freigegebenen Team; die Antwort ist als fremd gekennzeichnet.
    let made = a_svc
        .agent_remote_call(
            &agent,
            &target,
            AgentCall::CreateNote {
                title: "Mueller".into(),
                body_md: "Rahmenvertrag".into(),
                path: None,
                tags: vec![],
            },
        )
        .unwrap();
    assert_eq!(made["source"], "remote");
    let id: Id = made["data"]["id"].as_str().unwrap().parse().unwrap();
    let got = a_svc
        .agent_remote_call(&agent, &target, AgentCall::GetNote { id })
        .unwrap();
    assert_eq!(got["data"]["title"], "Mueller");
    let hits = a_svc.agent_remote_call(&agent, &target, search()).unwrap();
    assert!(hits["data"].is_array());
    // Bei B steht der Eintrag unter dem Agenten, nicht unter dem Nutzer.
    let (_, audit) = b
        .call(&mut alice, Method::GET, "/api/v1/audit", None, None)
        .await;
    assert!(
        audit.to_string().contains(&b_agent.id.to_string()),
        "{audit}"
    );

    // Anderes Team, andere Verbindung, falscher Aufrufer: 404.
    let other = format!("remote:{rid}/{}", slugs[1]);
    assert!(matches!(
        a_svc.agent_remote_call(&agent, &other, search()),
        Err(Error::NotFound)
    ));
    let elsewhere = format!("remote:{}/{}", Id::new(), slugs[0]);
    assert!(matches!(
        a_svc.agent_remote_call(&agent, &elsewhere, search()),
        Err(Error::NotFound)
    ));
    let user_actor = a_svc
        .authenticate(&{
            let (_, t) = a_svc
                .create_api_token(carol_id, "Web", ClientKind::Web, &scopes)
                .unwrap();
            t
        })
        .unwrap();
    assert!(matches!(
        a_svc.agent_remote_call(&user_actor, &target, search()),
        Err(Error::NotFound)
    ));

    // Verbietet B den Agenten das Schreiben, kommt das durch.
    let (status, _) = b
        .call(
            &mut alice,
            Method::PATCH,
            &format!("/api/v1/workspaces/{}", ids[0]),
            None,
            Some(json!({"agent_write": "off"})),
        )
        .await;
    assert!(status.is_success(), "{status}");
    let denied = a_svc.agent_remote_call(
        &agent,
        &target,
        AgentCall::CreateNote {
            title: "x".into(),
            body_md: String::new(),
            path: None,
            tags: vec![],
        },
    );
    assert!(matches!(denied, Err(Error::Upstream(_))), "{denied:?}");
    assert!(
        a_svc.agent_remote_call(&agent, &target, search()).is_ok(),
        "reading still works"
    );

    // Widerruf des Agent-Clients löscht die Freigaben.
    let admin = a_svc
        .authenticate(&{
            let (_, t) = a_svc
                .create_api_token(carol_id, "Admin", ClientKind::Web, &[Scope::Admin])
                .unwrap();
            t
        })
        .unwrap();
    a_svc.revoke_client(&admin, a_agent.id).unwrap();
    assert!(
        a_svc
            .list_remote_agent_grants(&admin, a_agent.id)
            .unwrap()
            .is_empty()
    );
}
