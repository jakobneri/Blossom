//! Webapp (Spec §14): statische Assets aus `web/dist`, im Release ins Binary eingebettet.
//! Unbekannte Pfade ohne Dateiendung liefern `index.html` (Client-Routing).

use axum::{
    http::{HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};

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

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path();
    if RESERVED.iter().any(|p| path.starts_with(p)) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let file = path.trim_start_matches('/');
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

    #[test]
    fn mime_types() {
        assert_eq!(
            mime("assets/index-abc.js"),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(mime("favicon.svg"), "image/svg+xml");
    }
}
