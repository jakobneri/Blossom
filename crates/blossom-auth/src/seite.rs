//! Vom Server erzeugte Seiten (Freigabe, Fehler bei der Anmeldung) im Design der neuen Oberfläche:
//! Creme und Schwarz, abends dunkel, Blüte, Pillenknöpfe. Statisches HTML ohne Script; die CSP bleibt streng
//! (`default-src 'none'`, nur Inline-Style), darum steht die Blüte als Inline-SVG im Text und es gibt keine
//! Schriftdateien, nur Systemschriften.

use axum::{
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};

const MARKE: &str = include_str!("marke.svg");

const STYLE: &str = "\
:root{--ground:#f6f3ee;--ink:#0a0a0a;--quiet:#5b5955}\
@media(prefers-color-scheme:dark){:root{--ground:#141413;--ink:#f1eef0;--quiet:#a3a0a2}}\
*{box-sizing:border-box}\
body{margin:0;min-height:100vh;min-height:100dvh;background:var(--ground);color:var(--ink);\
font:17px/1.5 'Atkinson Hyperlegible Next',system-ui,sans-serif}\
main{max-width:30rem;margin:0 auto;padding:max(2rem,env(safe-area-inset-top)) 1.25rem 2rem}\
svg.marke{display:block;width:56px;height:56px;margin-bottom:1.25rem;color:var(--ink)}\
h1{margin:0 0 1rem;font:700 clamp(2.2rem,10vw,3rem)/1 'Helvetica Neue',Arial,sans-serif;letter-spacing:-.036em}\
p{margin:0 0 1rem}small,.leise{color:var(--quiet);font-size:.95rem}\
code{font:.85em ui-monospace,SFMono-Regular,Menlo,monospace;overflow-wrap:anywhere}\
small code{color:var(--quiet)}\
ul{list-style:none;margin:1.25rem 0;padding:0}\
li{padding:.6rem 0;border-top:1px solid color-mix(in oklab,var(--ink) 20%,transparent)}\
li:last-child{border-bottom:1px solid color-mix(in oklab,var(--ink) 20%,transparent)}\
li small{display:block}\
.row{display:grid;grid-template-columns:1fr 1fr;gap:.75rem;margin-top:1.5rem}\
button{min-height:52px;padding:0 1rem;border:2px solid var(--ink);border-radius:999px;\
background:color-mix(in oklab,var(--ink) 8%,transparent);color:var(--ink);font:inherit;font-weight:700;cursor:pointer}\
button.ok{background:var(--ink);color:var(--ground)}\
button:focus-visible,a:focus-visible{outline:3px solid var(--ink);outline-offset:3px}\
a{color:inherit}";

/// Seite mit Blüte, Titel und `inner` (bereits maskiertes HTML).
pub(crate) fn page(title: &str, inner: &str) -> String {
    format!(
        "<!doctype html><html lang=\"de\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\
         <meta name=\"color-scheme\" content=\"light dark\"><meta name=\"robots\" content=\"noindex\">\
         <title>{t} · Blossom</title><style>{STYLE}</style></head>\
         <body><main>{svg}<h1>{t}</h1>{inner}</main></body></html>",
        t = escape(title),
        svg = MARKE.replacen("<svg ", "<svg class=\"marke\" aria-hidden=\"true\" ", 1)
    )
}

/// Antwort mit den Schutz-Headern für Seiten, die Formulare oder Fehler zeigen.
pub(crate) fn secure_html(status: StatusCode, body: String) -> Response {
    let mut res = (status, Html(body)).into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'",
        ),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    res
}

pub(crate) fn error_page(status: StatusCode, title: &str, msg: &str) -> Response {
    secure_html(status, page(title, &format!("<p>{}</p>", escape(msg))))
}

pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
