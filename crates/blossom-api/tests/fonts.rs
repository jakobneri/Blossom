use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode, header},
};
use blossom_service::{ClientKind, Service, Store, domain::Scope};
use serde_json::Value;
use tower::ServiceExt;

struct App {
    router: Router,
    user: String,
    other: String,
    agent: String,
}

fn app() -> App {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let owner = svc.ensure_owner("owner@example.com").unwrap();
    let second = svc.ensure_owner("second@example.com").unwrap();
    let all = [
        Scope::NotesRead,
        Scope::NotesWrite,
        Scope::KnowledgeRead,
        Scope::KnowledgeWrite,
    ];
    let user = svc
        .create_api_token(owner, "web", ClientKind::Web, &[Scope::Admin])
        .unwrap()
        .1;
    let other = svc
        .create_api_token(second, "web2", ClientKind::Web, &[Scope::Admin])
        .unwrap()
        .1;
    let agent = svc
        .create_api_token(owner, "agent", ClientKind::Agent, &all)
        .unwrap()
        .1;
    App {
        router: blossom_api::router(Arc::new(svc)),
        user,
        other,
        agent,
    }
}

/// Minimale sfnt-Datei (TrueType) mit einer Tabelle.
fn ttf() -> Vec<u8> {
    let mut b = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    b.extend_from_slice(b"head");
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&28u32.to_be_bytes());
    b.extend_from_slice(&4u32.to_be_bytes());
    b.extend_from_slice(&[1, 2, 3, 4]);
    b
}

fn multipart(name: Option<&str>, filename: &str, data: &[u8]) -> (String, Vec<u8>) {
    let boundary = "XBOUNDARYX";
    let mut body = Vec::new();
    if let Some(n) = name {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\n{n}\r\n")
                .as_bytes(),
        );
    }
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: font/ttf\r\n\r\n").as_bytes());
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

impl App {
    async fn send(&self, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let res = self.router.clone().oneshot(req).await.unwrap();
        let (st, headers) = (res.status(), res.headers().clone());
        let bytes = to_bytes(res.into_body(), 8 << 20).await.unwrap();
        (st, headers, bytes.to_vec())
    }

    async fn json(&self, method: Method, uri: &str, token: &str) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        let (st, _, b) = self.send(req).await;
        (st, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    async fn upload(
        &self,
        token: &str,
        name: Option<&str>,
        filename: &str,
        data: &[u8],
    ) -> (StatusCode, Value) {
        let (ct, body) = multipart(name, filename, data);
        let req = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/fonts")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, ct)
            .body(Body::from(body))
            .unwrap();
        let (st, _, b) = self.send(req).await;
        (st, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }
}

#[tokio::test]
async fn upload_list_serve_delete() {
    let a = app();
    let (st, font) = a.upload(&a.user, Some("Fraunces"), "x.ttf", &ttf()).await;
    assert_eq!(st, StatusCode::CREATED, "{font}");
    assert_eq!(font["format"], "ttf");
    let id = font["id"].as_str().unwrap().to_owned();
    assert_eq!(font["value"], format!("upload:{id}"));
    let (st, list) = a.json(Method::GET, "/api/v1/fonts", &a.user).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(list["total"], 1);

    let req = Request::builder()
        .uri(format!("/api/v1/fonts/{id}/file"))
        .header(header::AUTHORIZATION, format!("Bearer {}", a.user))
        .body(Body::empty())
        .unwrap();
    let (st, h, body) = a.send(req).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body, ttf());
    assert_eq!(h[header::CONTENT_TYPE], "font/ttf");
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["content-disposition"], "attachment");
    assert_eq!(h["content-security-policy"], "sandbox");
    assert!(
        h[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("immutable")
    );

    let (st, _) = a
        .json(Method::DELETE, &format!("/api/v1/fonts/{id}"), &a.user)
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = a
        .json(Method::GET, &format!("/api/v1/fonts/{id}/file"), &a.user)
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn content_decides_not_name_or_extension() {
    let a = app();
    for (fname, data) in [
        ("evil.woff2", &b"<svg onload=alert(1)></svg>"[..]),
        ("evil.ttf", b"%PDF-1.7 ....................."),
        ("empty.otf", b""),
    ] {
        let (st, err) = a.upload(&a.user, None, fname, data).await;
        assert_eq!(st, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{fname}: {err}");
        assert_eq!(err["error"], "unsupported_type");
    }
    // Eine echte Schrift mit falscher Endung ist in Ordnung, der Name kommt bereinigt aus der Datei.
    let (st, font) = a
        .upload(&a.user, None, "../../etc/My Font.png", &ttf())
        .await;
    assert_eq!(st, StatusCode::CREATED, "{font}");
    assert_eq!(font["name"], "My Font");
}

#[tokio::test]
async fn size_limit_applies_to_the_stream() {
    let a = app();
    let mut big = ttf();
    big.resize(1024 * 1024 + 1, 0);
    let (st, err) = a.upload(&a.user, None, "big.ttf", &big).await;
    assert_eq!(st, StatusCode::PAYLOAD_TOO_LARGE, "{err}");
    assert_eq!(err["error"], "too_large");
    assert_eq!(err["max_bytes"], 1024 * 1024);
    // Weit über dem Limit endet schon an der Body-Grenze.
    let mut huge = ttf();
    huge.resize(3 * 1024 * 1024, 0);
    let (st, _) = a.upload(&a.user, None, "huge.ttf", &huge).await;
    assert_eq!(st, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn names_are_validated_and_unique() {
    let a = app();
    for bad in [".hidden", "a/b", "x<y", &"n".repeat(41)] {
        let (st, err) = a.upload(&a.user, Some(bad), "x.ttf", &ttf()).await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {err}");
    }
    assert_eq!(
        a.upload(&a.user, Some("Mono"), "x.ttf", &ttf()).await.0,
        StatusCode::CREATED
    );
    let (st, err) = a.upload(&a.user, Some("mono"), "y.ttf", &ttf()).await;
    assert_eq!(st, StatusCode::CONFLICT, "{err}");
    // Ein anderer Nutzer darf denselben Namen haben.
    assert_eq!(
        a.upload(&a.other, Some("Mono"), "x.ttf", &ttf()).await.0,
        StatusCode::CREATED
    );
}

#[tokio::test]
async fn at_most_twenty_fonts() {
    let a = app();
    for i in 0..20 {
        let (st, e) = a
            .upload(&a.user, Some(&format!("f{i}")), "x.ttf", &ttf())
            .await;
        assert_eq!(st, StatusCode::CREATED, "{e}");
    }
    let (st, _) = a.upload(&a.user, Some("one more"), "x.ttf", &ttf()).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn agents_and_other_users_have_no_access() {
    let a = app();
    let (_, font) = a.upload(&a.user, Some("Mine"), "x.ttf", &ttf()).await;
    let id = font["id"].as_str().unwrap();
    for (method, uri) in [
        (Method::GET, "/api/v1/fonts".to_owned()),
        (Method::DELETE, format!("/api/v1/fonts/{id}")),
        (Method::GET, format!("/api/v1/fonts/{id}/file")),
    ] {
        let (st, _) = a.json(method.clone(), &uri, &a.agent).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "agent {method} {uri}");
    }
    assert_eq!(
        a.upload(&a.agent, None, "x.ttf", &ttf()).await.0,
        StatusCode::FORBIDDEN
    );
    // Fremde Schrift: 404, nie 403.
    let (st, _) = a
        .json(Method::GET, &format!("/api/v1/fonts/{id}/file"), &a.other)
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _) = a
        .json(Method::DELETE, &format!("/api/v1/fonts/{id}"), &a.other)
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (_, list) = a.json(Method::GET, "/api/v1/fonts", &a.other).await;
    assert_eq!(list["total"], 0);
}

#[tokio::test]
async fn missing_file_field_is_422() {
    let a = app();
    let boundary = "B";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nx\r\n--{boundary}--\r\n"
    );
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/fonts")
        .header(header::AUTHORIZATION, format!("Bearer {}", a.user))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(body))
        .unwrap();
    let (st, _, _) = a.send(req).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
}

impl App {
    async fn patch_settings(&self, token: &str, body: Value) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(Method::PATCH)
            .uri("/api/v1/settings")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let (st, _, b) = self.send(req).await;
        (st, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }
}

#[tokio::test]
async fn chosen_fonts_must_exist_and_fall_back_when_deleted() {
    let a = app();
    let (_, font) = a.upload(&a.user, Some("Fraunces"), "x.ttf", &ttf()).await;
    let id = font["id"].as_str().unwrap().to_owned();
    let (_, theirs) = a.upload(&a.other, Some("Fremd"), "y.ttf", &ttf()).await;
    let foreign = theirs["id"].as_str().unwrap().to_owned();

    for bad in [
        format!("upload:{foreign}"),
        "upload:00000000-0000-7000-8000-000000000000".to_owned(),
        "upload:nonsense".to_owned(),
    ] {
        let (st, body) = a
            .patch_settings(
                &a.user,
                serde_json::json!({ "set": { "ui.fonts.body": bad } }),
            )
            .await;
        assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {body}");
    }
    let (st, body) = a
        .patch_settings(
            &a.user,
            serde_json::json!({ "set": { "ui.fonts.body": format!("upload:{id}") } }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(
        body["values"]["ui"]["fonts"]["body"],
        format!("upload:{id}")
    );
    assert!(
        body["hints"]
            .as_array()
            .unwrap()
            .iter()
            .all(|h| h["code"] != "font_missing")
    );

    let (st, _) = a
        .json(Method::DELETE, &format!("/api/v1/fonts/{id}"), &a.user)
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, now) = a.json(Method::GET, "/api/v1/settings", &a.user).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(now["values"]["ui"]["fonts"]["body"], "atkinson", "{now}");
    let hints = now["hints"].as_array().unwrap();
    assert!(
        hints
            .iter()
            .any(|h| h["code"] == "font_missing" && h["field"] == "ui.fonts.body"),
        "{now}"
    );
    // Eine unabhängige Änderung bleibt möglich, obwohl der Wert noch auf die gelöschte Schrift zeigt.
    let (st, body) = a
        .patch_settings(
            &a.user,
            serde_json::json!({ "set": { "ui.fonts.size": 20 } }),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
}
