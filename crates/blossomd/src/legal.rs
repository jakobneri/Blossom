//! Öffentliche Rechtstexte `/privacy` und `/terms` (ohne Login, für die Google-OAuth-Freigabe).
//! Statisches HTML ohne Script, damit auch Crawler den Inhalt sehen.

use axum::{
    Router,
    http::{HeaderValue, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};

const CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; \
    frame-ancestors 'none'; form-action 'none'";

const STYLE: &str = "body{font:16px/1.6 system-ui,sans-serif;max-width:42rem;margin:2rem auto;\
    padding:0 1rem;color:#222}h1{font-size:1.6rem}h2{font-size:1.2rem;margin-top:2rem}\
    a{color:#b03060}footer{margin-top:3rem;font-size:.9rem;color:#666}";

const PRIVACY: &str = include_str!("legal/privacy.html");
const TERMS: &str = include_str!("legal/terms.html");

pub fn router<S: Clone + Send + Sync + 'static>(contact: Option<String>) -> Router<S> {
    let contact = contact
        .map(|c| escape(&c))
        .unwrap_or_else(|| "(not configured / nicht konfiguriert)".into());
    let privacy = page("Privacy policy / Datenschutzerklärung", PRIVACY, &contact);
    let terms = page("Terms / Nutzungsbedingungen", TERMS, &contact);
    Router::new()
        .route("/privacy", get(move || serve(privacy.clone())))
        .route("/terms", get(move || serve(terms.clone())))
}

async fn serve(body: String) -> Response {
    let mut res = Html(body).into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=300"),
    );
    res
}

fn page(title: &str, body: &str, contact: &str) -> String {
    format!(
        "<!doctype html><html lang=\"de\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{title} · Blossom</title><style>{STYLE}</style></head><body>{}\
         <footer><a href=\"/\">Blossom</a> · <a href=\"/privacy\">Privacy</a> · \
         <a href=\"/terms\">Terms</a></footer></body></html>",
        body.replace("{{contact}}", contact)
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn pages_are_public_and_show_contact() {
        let app: Router = router(Some("me@example.com".into()));
        for path in ["/privacy", "/terms"] {
            let res = app
                .clone()
                .oneshot(Request::get(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), 200);
            let body = axum::body::to_bytes(res.into_body(), 1 << 20)
                .await
                .unwrap();
            assert!(String::from_utf8_lossy(&body).contains("me@example.com"));
        }
    }
}
