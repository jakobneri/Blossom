//! Ganzer Login-Ablauf gegen einen nachgebauten Google-Token-Endpunkt.

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    routing::post,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use blossom_auth::{GoogleLogin, GoogleOidc, google_router};
use blossom_service::{Service, Store};
use serde_json::json;
use tower::ServiceExt;

fn id_token(nonce: &str, email: &str) -> String {
    let claims = json!({
        "iss": "https://accounts.google.com", "aud": "cid", "exp": 4_000_000_000i64,
        "sub": "google-1", "nonce": nonce, "email": email, "email_verified": true, "name": "Jakob"
    });
    format!("e30.{}.sig", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

fn query_param(url: &str, key: &str) -> String {
    url.split(['?', '&'])
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.to_owned())
        .unwrap()
}

fn set_cookies(res: &axum::response::Response) -> Vec<String> {
    res.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().to_owned())
        .collect()
}

async fn setup(email: &'static str) -> (Router, Arc<Mutex<String>>) {
    // Nachgebauter Token-Endpunkt: antwortet mit einem ID-Token zur zuletzt gesehenen nonce.
    let nonce = Arc::new(Mutex::new(String::new()));
    let n = Arc::clone(&nonce);
    let fake = Router::new().route(
        "/token",
        post(move || {
            let n = n.lock().unwrap().clone();
            async move { Json(json!({ "id_token": id_token(&n, email), "access_token": "x" })) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });

    let svc = Arc::new(Service::new(Store::open_in_memory().unwrap()));
    svc.ensure_owner("jakob@example.com").unwrap();
    let google = GoogleLogin {
        oidc: Arc::new(GoogleOidc::with_endpoints(
            "cid".into(),
            "secret".into(),
            "http://localhost/oauth/google/callback".into(),
            "https://accounts.example/auth".into(),
            format!("http://{addr}/token"),
        )),
        allowed_accounts: Arc::new(vec!["jakob@example.com".into()]),
        secure_cookies: false,
        backup: None,
    };
    let app = blossom_api::router(Arc::clone(&svc)).merge(google_router(svc, google));
    (app, nonce)
}

async fn start_login(app: &Router, nonce: &Arc<Mutex<String>>) -> (String, String) {
    let res = app
        .clone()
        .oneshot(
            Request::get("/oauth/google/login?next=/notes")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(res.status().is_redirection());
    let location = res.headers()[header::LOCATION].to_str().unwrap().to_owned();
    assert!(location.starts_with("https://accounts.example/auth?"));
    *nonce.lock().unwrap() = query_param(&location, "nonce");
    let login_cookie = set_cookies(&res)[0].split(';').next().unwrap().to_owned();
    (query_param(&location, "state"), login_cookie)
}

#[tokio::test(flavor = "multi_thread")]
async fn login_session_csrf_logout() {
    let (app, nonce) = setup("jakob@example.com").await;
    let (state, login_cookie) = start_login(&app, &nonce).await;

    // Ohne Login-Cookie (anderer Browser): abgelehnt.
    let res = app
        .clone()
        .oneshot(
            Request::get(format!("/oauth/google/callback?code=c&state={state}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = app
        .clone()
        .oneshot(
            Request::get(format!("/oauth/google/callback?code=c&state={state}"))
                .header(header::COOKIE, &login_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        res.status(),
        StatusCode::SEE_OTHER,
        "{:?}",
        to_bytes(res.into_body(), 1024).await
    );
    assert_eq!(res.headers()[header::LOCATION], "/notes");
    let cookies = set_cookies(&res);
    assert!(cookies[0].contains("HttpOnly") && cookies[0].contains("SameSite=Lax"));
    let session = cookies[0].split(';').next().unwrap().to_owned();

    // State ist verbraucht.
    let res = app
        .clone()
        .oneshot(
            Request::get(format!("/oauth/google/callback?code=c&state={state}"))
                .header(header::COOKIE, &login_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = app
        .clone()
        .oneshot(
            Request::get("/api/v1/session")
                .header(header::COOKIE, &session)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let info: serde_json::Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(info["email"], "jakob@example.com");
    assert_eq!(info["role"], "admin");
    let csrf = info["csrf_token"].as_str().unwrap().to_owned();

    let create = |csrf: Option<&str>| {
        let mut r = Request::post("/api/v1/notes")
            .header(header::COOKIE, &session)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = csrf {
            r = r.header("x-csrf-token", c);
        }
        r.body(Body::from(r#"{"title":"Aus dem Browser"}"#))
            .unwrap()
    };
    assert_eq!(
        app.clone().oneshot(create(None)).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.clone()
            .oneshot(create(Some("wrong")))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.clone()
            .oneshot(create(Some(&csrf)))
            .await
            .unwrap()
            .status(),
        StatusCode::CREATED
    );

    let res = app
        .clone()
        .oneshot(
            Request::post("/api/v1/session/logout")
                .header(header::COOKIE, &session)
                .header("x-csrf-token", &csrf)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = app
        .clone()
        .oneshot(
            Request::get("/api/v1/session")
                .header(header::COOKIE, &session)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread")]
async fn foreign_account_is_rejected() {
    let (app, nonce) = setup("stranger@example.com").await;
    let (state, login_cookie) = start_login(&app, &nonce).await;
    let res = app
        .clone()
        .oneshot(
            Request::get(format!("/oauth/google/callback?code=c&state={state}"))
                .header(header::COOKIE, &login_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert!(set_cookies(&res).is_empty());
    // Die Fehlerseite hat das neue Design und die strenge CSP.
    assert!(
        res.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .contains("default-src 'none'")
    );
    let body = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    let html = String::from_utf8_lossy(&body);
    assert!(html.contains("nicht zugelassen") && html.contains("<svg class=\"marke\""));
}

#[tokio::test]
async fn backup_consent_needs_a_configured_sink() {
    let (app, _) = setup("jakob@example.com").await;
    let res = app
        .oneshot(
            Request::get("/oauth/google/backup")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}
