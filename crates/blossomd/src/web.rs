//! Webapp (Spec §14): statische Assets aus `web/dist`, im Release ins Binary eingebettet.
//! Unbekannte Pfade ohne Dateiendung liefern `index.html` (Client-Routing).

use std::sync::Arc;

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use blossom_service::{SESSION_COOKIE, Service};

#[derive(rust_embed::Embed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct Assets;

/// Strikt: kein Inline-Script, keine fremden Quellen. Inline-Styles nur, weil CodeMirror
/// und three.js Stile per `<style>` setzen.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob:; connect-src 'self'; worker-src 'self' blob:; font-src 'self'; \
    object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

/// Präfixe, die nie auf die Webapp fallen (sonst bekäme ein Agent HTML statt 404).
const RESERVED: [&str; 5] = ["/api/", "/mcp", "/oauth/", "/.well-known/", "/health"];

/// Seite der neuen Oberfläche; nur über `/neu` erreichbar.
const NEU: &str = "neu.html";

/// Neue Oberfläche (ADR 0026): `/neu` gibt es nur, wenn der angemeldete Nutzer
/// `ui.neu_enabled` nicht ausgeschaltet hat (Standard: an), sonst 404. Die Startseite `/`
/// leitet dann dorthin; alle anderen Pfade und die alte Oberfläche unter `/f/` bleiben.
pub fn neu_router(service: Arc<Service>) -> Router {
    Router::new()
        .route("/", get(serve_root))
        .route("/neu", get(serve_neu))
        .route("/neu/", get(serve_neu))
        .route("/neu/{*rest}", get(serve_neu))
        .with_state(service)
}

async fn serve_root(State(service): State<Arc<Service>>, headers: HeaderMap, uri: Uri) -> Response {
    let Some(token) = blossom_auth::read_cookie(&headers, SESSION_COOKIE) else {
        return serve(uri).await;
    };
    let enabled = tokio::task::spawn_blocking(move || neu_enabled(&service, &token))
        .await
        .unwrap_or(false);
    if enabled && Assets::get(NEU).is_some() {
        Redirect::temporary("/neu").into_response()
    } else {
        serve(uri).await
    }
}

async fn serve_neu(State(service): State<Arc<Service>>, headers: HeaderMap) -> Response {
    let Some(token) = blossom_auth::read_cookie(&headers, SESSION_COOKIE) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let enabled = tokio::task::spawn_blocking(move || neu_enabled(&service, &token))
        .await
        .unwrap_or(false);
    match Assets::get(NEU) {
        Some(page) if enabled => respond(NEU, page.data.into_owned()),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

fn neu_enabled(service: &Service, token: &str) -> bool {
    service
        .authenticate_session(token)
        .and_then(|s| service.get_settings(&s.actor))
        .is_ok_and(|s| s.values["ui"]["neu_enabled"] == true)
}

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path();
    if RESERVED.iter().any(|p| path.starts_with(p)) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let file = path.trim_start_matches('/');
    if file == NEU {
        return StatusCode::NOT_FOUND.into_response();
    }
    if !file.is_empty()
        && let Some(asset) = Assets::get(file)
    {
        return respond(file, asset.data.into_owned());
    }
    let last = file.rsplit('/').next().unwrap_or_default();
    if last.contains('.') {
        return StatusCode::NOT_FOUND.into_response();
    }
    match Assets::get("index.html") {
        Some(index) => respond("index.html", index.data.into_owned()),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            "Webapp nicht gebaut: `cd web && npm ci && npm run build`, dann blossomd neu bauen.\n",
        )
            .into_response(),
    }
}

fn respond(file: &str, body: Vec<u8>) -> Response {
    let mut res = body.into_response();
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime(file)));
    // Vite hängt Hashes an alles unter assets/; der Rest muss frisch geladen werden.
    let cache = if file.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if file.ends_with(".html") {
        h.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        );
    }
    res
}

fn mime(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reserved_paths_and_spa_fallback() {
        let get = |p: &'static str| serve(Uri::from_static(p));
        assert_eq!(get("/api/v1/nope").await.status(), StatusCode::NOT_FOUND);
        assert_eq!(get("/mcp").await.status(), StatusCode::NOT_FOUND);
        assert_eq!(get("/missing.js").await.status(), StatusCode::NOT_FOUND);
        // Mit oder ohne gebaute Webapp: Client-Routen fallen auf index.html.
        let res = get("/notes/Projekte/x").await;
        assert!(matches!(
            res.status(),
            StatusCode::OK | StatusCode::SERVICE_UNAVAILABLE
        ));
        if res.status() == StatusCode::OK {
            assert!(res.headers().contains_key(header::CONTENT_SECURITY_POLICY));
        }
    }

    #[tokio::test]
    async fn neu_needs_session_and_switch() {
        use axum::{body::Body, http::Request};
        use blossom_service::{ClientKind, SettingsPatch, Store, domain::Scope};
        use tower::ServiceExt;

        let svc = Arc::new(Service::new(Store::open_in_memory().unwrap()));
        let owner = svc.ensure_owner("test@example.com").unwrap();
        let (_, token) = svc
            .create_api_token(owner, "test", ClientKind::Web, &[Scope::Admin])
            .unwrap();
        let session = svc.login_api_token(&token).unwrap().0.token;
        let status = async |path: &str, session: Option<&str>| {
            let mut req = Request::get(path);
            if let Some(s) = session {
                req = req.header(header::COOKIE, format!("{SESSION_COOKIE}={s}"));
            }
            neu_router(Arc::clone(&svc))
                .fallback(get(serve))
                .oneshot(req.body(Body::empty()).unwrap())
                .await
                .unwrap()
                .status()
        };
        let paths = ["/neu", "/neu/", "/neu/einstellungen/felder"];
        // Ohne gebaute Webapp fehlt die Seite selbst; der Schalter wirkt trotzdem.
        let built = Assets::get(NEU).is_some();
        let page = if built {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        };
        let home = if built {
            StatusCode::TEMPORARY_REDIRECT
        } else {
            StatusCode::OK
        };
        // Standard: an.
        assert!(neu_enabled(&svc, &session) && !neu_enabled(&svc, "wrong"));
        for path in paths {
            assert_eq!(status(path, Some(&session)).await, page);
            assert_eq!(status(path, None).await, StatusCode::NOT_FOUND);
            assert_eq!(status(path, Some("wrong")).await, StatusCode::NOT_FOUND);
        }
        assert_eq!(
            status("/neu.html", Some(&session)).await,
            StatusCode::NOT_FOUND
        );
        // Startseite: angemeldet auf die neue Oberfläche, sonst die alte (Anmeldung).
        if built {
            assert_eq!(status("/", Some(&session)).await, home);
            assert_eq!(status("/", None).await, StatusCode::OK);
        }

        // Ausgeschaltet: /neu gibt es nicht, `/` bleibt die alte Oberfläche.
        let actor = svc.authenticate_session(&session).unwrap().actor;
        let patch = SettingsPatch {
            toml: Some("[ui]\nneu_enabled = false\n".into()),
            ..Default::default()
        };
        svc.update_settings(&actor, patch).unwrap();
        assert!(!neu_enabled(&svc, &session));
        for path in paths {
            assert_eq!(status(path, Some(&session)).await, StatusCode::NOT_FOUND);
        }
        assert_ne!(
            status("/", Some(&session)).await,
            StatusCode::TEMPORARY_REDIRECT
        );
    }

    #[test]
    fn mime_types() {
        assert_eq!(
            mime("assets/index-abc.js"),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(mime("favicon.svg"), "image/svg+xml");
    }
}
