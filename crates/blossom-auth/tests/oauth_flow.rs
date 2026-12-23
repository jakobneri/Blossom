//! Agent verbindet sich: Discovery → DCR → Consent → Token → API → Refresh-Rotation.

use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use blossom_auth::{OAuthServer, oauth_router};
use blossom_service::{GoogleIdentity, Service, Store, oauth::pkce_s256};
use serde_json::{Value, json};
use tower::ServiceExt;

const ISSUER: &str = "https://blossom.example";
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";

struct T {
    app: Router,
    session: String,
    csrf: String,
}

fn setup() -> T {
    let svc = Arc::new(Service::new(Store::open_in_memory().unwrap()));
    svc.ensure_owner("jakob@example.com").unwrap();
    let s = svc
        .login_google(
            &GoogleIdentity {
                sub: "g".into(),
                email: "jakob@example.com".into(),
                email_verified: true,
                name: None,
            },
            &["jakob@example.com".into()],
        )
        .unwrap();
    let csrf = svc.authenticate_session(&s.token).unwrap().csrf;
    let app = blossom_api::router(Arc::clone(&svc)).merge(oauth_router(
        svc,
        OAuthServer {
            issuer: ISSUER.into(),
            google_login: true,
        },
    ));
    T {
        app,
        session: format!("blossom_session={}", s.token),
        csrf,
    }
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, String) {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

fn form(uri: &str, body: &str) -> Request<Body> {
    Request::post(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn param(location: &str, key: &str) -> Option<String> {
    location
        .split(['?', '&'])
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.to_owned())
}

#[tokio::test(flavor = "multi_thread")]
async fn full_agent_flow() {
    let t = setup();

    // Discovery
    let (s, _, body) = send(
        &t.app,
        Request::get("/.well-known/oauth-protected-resource/mcp")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let prm: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(prm["resource"], "https://blossom.example/mcp");
    assert_eq!(prm["authorization_servers"][0], ISSUER);
    let (_, _, body) = send(
        &t.app,
        Request::get("/.well-known/oauth-authorization-server")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let asm: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(asm["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(asm["client_id_metadata_document_supported"], true);

    // DCR (wie Claude Code mit Loopback-Redirect)
    let reg = json!({"client_name": "Claude Code", "redirect_uris": ["http://localhost/callback"], "token_endpoint_auth_method": "none"});
    let (s, _, body) = send(
        &t.app,
        Request::post("/oauth/register")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(reg.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{body}");
    let client_id = serde_json::from_str::<Value>(&body).unwrap()["client_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let (s, _, body) = send(
        &t.app,
        Request::post("/oauth/register")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"redirect_uris": ["http://evil.example/cb"]}).to_string(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(body.contains("invalid_redirect_uri"));

    // Autorisierung, beliebiger Loopback-Port
    let redirect = "http://localhost:51234/callback";
    let q = format!(
        "response_type=code&client_id={}&redirect_uri={}&scope={}&state=xyz&code_challenge={}&code_challenge_method=S256&resource={}",
        enc(&client_id),
        enc(redirect),
        enc("notes:read notes:write"),
        pkce_s256(VERIFIER),
        enc("https://blossom.example/mcp")
    );

    // Ohne Session: zum Google-Login, danach zurück.
    let (s, h, _) = send(
        &t.app,
        Request::get(format!("/oauth/authorize?{q}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert!(s.is_redirection());
    assert!(
        h[header::LOCATION]
            .to_str()
            .unwrap()
            .starts_with("/oauth/google/login?next=%2Foauth%2Fauthorize%3F")
    );

    // Mit Session: Consent-Screen
    let (s, h, html) = send(
        &t.app,
        Request::get(format!("/oauth/authorize?{q}"))
            .header(header::COOKIE, &t.session)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        html.contains("Claude Code")
            && html.contains("localhost")
            && html.contains("Deine Einträge lesen")
    );
    // Neues Design: Name, Weiterleitung, Art der Registrierung, Rechte samt Namen und beide Knöpfe bleiben sichtbar.
    for needle in [
        "Weiterleitung an",
        "selbst registriert",
        "notes:read",
        "name=\"csrf\"",
        "name=\"decision\" value=\"deny\"",
        "name=\"decision\" value=\"allow\"",
        "#f6f3ee",
        "<svg class=\"marke\"",
    ] {
        assert!(html.contains(needle), "fehlt: {needle}");
    }
    assert!(!html.contains("Notizen") && !html.contains("#f28db2"));
    assert!(
        h[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );

    // Falsches CSRF
    let (s, _, _) = send(&t.app, {
        let mut r = form("/oauth/authorize", &format!("{q}&csrf=nope&decision=allow"));
        r.headers_mut()
            .insert(header::COOKIE, t.session.parse().unwrap());
        r
    })
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Erlauben
    let (s, h, _) = send(&t.app, {
        let mut r = form(
            "/oauth/authorize",
            &format!("{q}&csrf={}&decision=allow", t.csrf),
        );
        r.headers_mut()
            .insert(header::COOKIE, t.session.parse().unwrap());
        r
    })
    .await;
    assert!(s.is_redirection());
    let loc = h[header::LOCATION].to_str().unwrap().to_owned();
    assert!(loc.starts_with(redirect), "{loc}");
    assert_eq!(param(&loc, "state").as_deref(), Some("xyz"));
    assert_eq!(param(&loc, "iss").as_deref(), Some(enc(ISSUER).as_str()));
    let code = param(&loc, "code").unwrap();

    // Token: falscher Verifier, dann richtig, dann Wiederverwendung
    let token_body = |verifier: &str| {
        format!(
            "grant_type=authorization_code&code={code}&redirect_uri={}&code_verifier={verifier}&client_id={}&resource={}",
            enc(redirect),
            enc(&client_id),
            enc("https://blossom.example/mcp")
        )
    };
    let wrong = "x".repeat(50);
    let (s, _, body) = send(&t.app, form("/oauth/token", &token_body(&wrong))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(body.contains("invalid_grant"));
    // Der Code ist nach dem Fehlversuch verbraucht (einmalig).
    let (s, _, _) = send(&t.app, form("/oauth/token", &token_body(VERIFIER))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Neuer Durchlauf für einen gültigen Code
    let (_, h, _) = send(&t.app, {
        let mut r = form(
            "/oauth/authorize",
            &format!("{q}&csrf={}&decision=allow", t.csrf),
        );
        r.headers_mut()
            .insert(header::COOKIE, t.session.parse().unwrap());
        r
    })
    .await;
    let code2 = param(h[header::LOCATION].to_str().unwrap(), "code").unwrap();
    let body2 = token_body(VERIFIER).replace(&code, &code2);
    let (s, h, body) = send(&t.app, form("/oauth/token", &body2)).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(h[header::CACHE_CONTROL], "no-store");
    let tok: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(tok["token_type"], "Bearer");
    assert_eq!(tok["scope"], "notes:read notes:write");
    let access = tok["access_token"].as_str().unwrap().to_owned();
    let refresh = tok["refresh_token"].as_str().unwrap().to_owned();

    // Access-Token funktioniert an der API, Agent-Quelle, Scopes greifen
    let (s, _, body) = send(
        &t.app,
        Request::post("/api/v1/notes")
            .header(header::AUTHORIZATION, format!("Bearer {access}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"title":"Von Claude"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{body}");
    assert!(body.contains(r#""source":"agent""#));
    let (s, _, _) = send(
        &t.app,
        Request::get("/api/v1/knowledge")
            .header(header::AUTHORIZATION, format!("Bearer {access}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Refresh-Rotation
    let refresh_body = |r: &str| {
        format!(
            "grant_type=refresh_token&refresh_token={r}&client_id={}",
            enc(&client_id)
        )
    };
    let (s, _, body) = send(&t.app, form("/oauth/token", &refresh_body(&refresh))).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let new: Value = serde_json::from_str(&body).unwrap();
    let new_access = new["access_token"].as_str().unwrap().to_owned();

    // Altes Refresh-Token nochmal: Diebstahl angenommen, ganze Familie widerrufen
    let (s, _, _) = send(&t.app, form("/oauth/token", &refresh_body(&refresh))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = send(
        &t.app,
        Request::get("/api/v1/notes")
            .header(header::AUTHORIZATION, format!("Bearer {new_access}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_requests_do_not_redirect_to_unknown_targets() {
    let t = setup();
    // Unbekannter Client: Fehlerseite statt Weiterleitung.
    let (s, h, _) = send(
        &t.app,
        Request::get("/oauth/authorize?response_type=code&client_id=nope&redirect_uri=https%3A%2F%2Fevil.example%2Fcb")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(h.get(header::LOCATION).is_none());

    // Unbekannter Grant-Typ
    let (s, _, body) = send(
        &t.app,
        form("/oauth/token", "grant_type=password&client_id=x"),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(body.contains("unsupported_grant_type"));
}

#[tokio::test(flavor = "multi_thread")]
async fn android_app_flow() {
    let t = setup();

    // Die App registriert sich mit privatem Schema und ihrer software_id (ADR 0007).
    let redirect = "com.n3ri.blossom:/oauth/callback";
    let reg = json!({
        "client_name": "Blossom Android",
        "redirect_uris": [redirect],
        "token_endpoint_auth_method": "none",
        "software_id": "blossom-android"
    });
    let (s, _, body) = send(
        &t.app,
        Request::post("/oauth/register")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(reg.to_string()))
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{body}");
    let client_id = serde_json::from_str::<Value>(&body).unwrap()["client_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let scope = "notes:read notes:write knowledge:read stats:read";
    let q = format!(
        "response_type=code&client_id={}&redirect_uri={}&scope={}&state=s1&code_challenge={}&code_challenge_method=S256",
        enc(&client_id),
        enc(redirect),
        enc(scope),
        pkce_s256(VERIFIER),
    );
    let (s, _, html) = send(
        &t.app,
        Request::get(format!("/oauth/authorize?{q}"))
            .header(header::COOKIE, &t.session)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(html.contains("Statistik ansehen"));
    let (s, h, _) = send(&t.app, {
        let mut r = form(
            "/oauth/authorize",
            &format!("{q}&csrf={}&decision=allow", t.csrf),
        );
        r.headers_mut()
            .insert(header::COOKIE, t.session.parse().unwrap());
        r
    })
    .await;
    assert!(s.is_redirection());
    let loc = h[header::LOCATION].to_str().unwrap().to_owned();
    assert!(loc.starts_with(redirect), "{loc}");
    let code = param(&loc, "code").unwrap();
    let (s, _, body) = send(
        &t.app,
        form(
            "/oauth/token",
            &format!(
                "grant_type=authorization_code&code={code}&redirect_uri={}&code_verifier={VERIFIER}&client_id={}",
                enc(redirect),
                enc(&client_id)
            ),
        ),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let tok: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(tok["scope"], scope);
    let access = tok["access_token"].as_str().unwrap().to_owned();

    // Notizen der App tragen source=android, Statistik ist lesbar, Verwaltung nicht.
    let (s, _, body) = send(
        &t.app,
        Request::post("/api/v1/notes")
            .header(header::AUTHORIZATION, format!("Bearer {access}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"title":"Vom Handy"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{body}");
    assert!(body.contains(r#""source":"android""#));
    let get = |path: &str| {
        Request::get(path)
            .header(header::AUTHORIZATION, format!("Bearer {access}"))
            .body(Body::empty())
            .unwrap()
    };
    let (s, _, body) = send(&t.app, get("/api/v1/stats?days=7")).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let (s, _, _) = send(&t.app, get("/api/v1/audit")).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}
