//! HTTP-Seite des OAuth-2.1-Servers: Discovery (RFC 9728, RFC 8414), Registrierung
//! (RFC 7591), Client-ID-Metadaten-Dokumente, Autorisierung mit Consent-Screen,
//! Token- und Widerrufs-Endpunkt. Die Regeln selbst liegen in `blossom_service::oauth`.

use std::{sync::Arc, time::Duration};

use axum::{
    Form, Json, Router,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use blossom_service::{
    SESSION_COOKIE, Service,
    domain::Scope,
    oauth::{self, AuthRequest, DcrRequest, OAuthClient, OAuthError, Registration},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::util::{encode, query, read_cookie};

const CIMD_MAX_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone)]
pub struct OAuthServer {
    /// Öffentliche Basis-URL ohne Slash am Ende, zugleich `issuer`.
    pub issuer: String,
    /// Ob `/oauth/google/login` verfügbar ist (für die Anmeldung vor dem Consent).
    pub google_login: bool,
}

impl OAuthServer {
    /// Kanonische URI der geschützten Ressource (MCP-Endpunkt).
    pub fn resource(&self) -> String {
        format!("{}/mcp", self.issuer)
    }

    pub fn resource_metadata_url(&self) -> String {
        format!("{}/.well-known/oauth-protected-resource/mcp", self.issuer)
    }
}

#[derive(Clone)]
struct St {
    service: Arc<Service>,
    cfg: Arc<OAuthServer>,
    agent: ureq::Agent,
}

pub fn oauth_router(service: Arc<Service>, cfg: OAuthServer) -> Router {
    let st = St {
        service,
        cfg: Arc::new(cfg),
        agent: crate::http_agent(Duration::from_secs(5)),
    };
    Router::new()
        .route(
            "/.well-known/oauth-protected-resource",
            get(resource_metadata),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(resource_metadata),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(server_metadata),
        )
        .route("/oauth/register", post(register))
        .route("/oauth/authorize", get(authorize).post(decide))
        .route("/oauth/token", post(token))
        .route("/oauth/revoke", post(revoke))
        .with_state(st)
}

fn scope_names() -> Vec<&'static str> {
    oauth::OAUTH_SCOPES.iter().map(|s| s.as_str()).collect()
}

async fn resource_metadata(State(st): State<St>) -> Response {
    no_store(Json(json!({
        "resource": st.cfg.resource(),
        "authorization_servers": [st.cfg.issuer],
        "scopes_supported": scope_names(),
        "bearer_methods_supported": ["header"],
        "resource_name": "Blossom",
    })))
}

async fn server_metadata(State(st): State<St>) -> Response {
    let i = &st.cfg.issuer;
    no_store(Json(json!({
        "issuer": i,
        "authorization_endpoint": format!("{i}/oauth/authorize"),
        "token_endpoint": format!("{i}/oauth/token"),
        "registration_endpoint": format!("{i}/oauth/register"),
        "revocation_endpoint": format!("{i}/oauth/revoke"),
        "scopes_supported": scope_names(),
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none", "client_secret_post", "client_secret_basic"],
        "revocation_endpoint_auth_methods_supported": ["none", "client_secret_post", "client_secret_basic"],
        "client_id_metadata_document_supported": true,
        "authorization_response_iss_parameter_supported": true,
    })))
}

fn no_store(body: impl IntoResponse) -> Response {
    let mut res = body.into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

#[derive(Serialize)]
struct ErrorJson<'a> {
    error: &'a str,
    error_description: &'a str,
}

fn oauth_error(e: &OAuthError) -> Response {
    let status = match e {
        OAuthError::InvalidClient(_) => StatusCode::UNAUTHORIZED,
        OAuthError::ServerError => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    no_store((
        status,
        Json(ErrorJson {
            error: e.code(),
            error_description: e.description(),
        }),
    ))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, OAuthError> + Send + 'static,
) -> Result<T, OAuthError> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or(Err(OAuthError::ServerError))
}

// ---- Registrierung ---------------------------------------------------------

async fn register(State(st): State<St>, body: axum::body::Bytes) -> Response {
    let req: DcrRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return oauth_error(&OAuthError::InvalidClientMetadata(e.to_string())),
    };
    let svc = st.service.clone();
    match blocking(move || svc.register_client(req)).await {
        Ok(res) => no_store((StatusCode::CREATED, Json(res))),
        Err(e) => oauth_error(&e),
    }
}

// ---- Client auflösen (DB oder Metadaten-Dokument) -----------------------------

#[derive(Deserialize)]
struct CimdDocument {
    client_id: String,
    client_name: Option<String>,
    #[serde(default)]
    redirect_uris: Vec<String>,
}

/// Ziele, die ein öffentlich erreichbarer Client nie haben darf (SSRF-Schutz).
fn forbidden_host(url: &str) -> bool {
    let host = url
        .trim_start_matches("https://")
        .split(['/', '?', ':'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.starts_with('[')
        || host.parse::<std::net::Ipv4Addr>().is_ok()
        || !host.contains('.')
}

fn fetch_cimd(agent: &ureq::Agent, client_id: &str) -> Result<CimdDocument, OAuthError> {
    let bad = |m: String| OAuthError::InvalidClient(m);
    if forbidden_host(client_id) {
        return Err(bad("client metadata host is not allowed".into()));
    }
    let mut res = agent
        .get(client_id)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| bad(format!("could not fetch client metadata: {e}")))?;
    if !res.status().is_success() {
        return Err(bad(format!("client metadata returned {}", res.status())));
    }
    let text = res
        .body_mut()
        .with_config()
        .limit(CIMD_MAX_BYTES)
        .read_to_string()
        .map_err(|e| bad(format!("client metadata unreadable: {e}")))?;
    let doc: CimdDocument =
        serde_json::from_str(&text).map_err(|e| bad(format!("client metadata invalid: {e}")))?;
    if doc.client_id != client_id {
        return Err(bad("client_id in metadata does not match its URL".into()));
    }
    Ok(doc)
}

async fn resolve_client(st: &St, client_id: &str) -> Result<OAuthClient, OAuthError> {
    let svc = st.service.clone();
    let id = client_id.to_owned();
    let known = blocking(move || svc.oauth_client(&id).map_err(OAuthError::from)).await?;
    let now = blossom_service::domain::now();
    match known {
        Some(c) if c.registration != Registration::Cimd => Ok(c),
        Some(c) if now - c.updated_at < oauth::CIMD_MAX_AGE_MS => Ok(c),
        _ if oauth::is_cimd_client_id(client_id) => {
            let svc = st.service.clone();
            let agent = st.agent.clone();
            let id = client_id.to_owned();
            blocking(move || {
                let doc = fetch_cimd(&agent, &id)?;
                svc.upsert_cimd_client(&id, doc.client_name.as_deref(), &doc.redirect_uris)
            })
            .await
        }
        _ => Err(OAuthError::InvalidClient("unknown client_id".into())),
    }
}

// ---- Autorisierung -----------------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
struct AuthorizeParams {
    response_type: Option<String>,
    client_id: Option<String>,
    redirect_uri: Option<String>,
    scope: Option<String>,
    state: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    resource: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Decision {
    #[serde(flatten)]
    params: AuthorizeParams,
    csrf: String,
    decision: String,
}

fn error_page(status: StatusCode, msg: &str) -> Response {
    let body = page(
        "Anmeldung nicht möglich",
        &format!("<p>{}</p>", escape(msg)),
    );
    secure_html(status, body)
}

fn secure_html(status: StatusCode, body: String) -> Response {
    let mut res = (status, Html(body)).into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    res
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn page(title: &str, inner: &str) -> String {
    format!(
        r#"<!doctype html><html lang="de"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{t} · Blossom</title>
<style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:linear-gradient(#232634,#0d0f15);color:#f5f5f7;font:16px/1.5 system-ui,sans-serif}}
main{{max-width:28rem;padding:2rem;background:#1b1e29;border-radius:1rem;box-shadow:0 10px 40px #0008}}h1{{font-size:1.3rem;color:#fbd3e0;margin-top:0}}
ul{{padding-left:1.2rem}}code{{color:#f28db2}}.row{{display:flex;gap:.75rem;margin-top:1.5rem}}button{{flex:1;padding:.7rem;border:0;border-radius:.6rem;font-size:1rem;cursor:pointer}}
.ok{{background:#f28db2;color:#1b1e29;font-weight:600}}.no{{background:#2e3243;color:#f5f5f7}}small{{color:#9aa0b4}}</style></head>
<body><main><h1>{t}</h1>{inner}</main></body></html>"#,
        t = escape(title)
    )
}

fn scope_label(s: Scope) -> &'static str {
    match s {
        Scope::NotesRead => "Notizen lesen",
        Scope::NotesWrite => "Notizen anlegen und ändern",
        Scope::KnowledgeRead => "Agent-Wissen lesen",
        Scope::KnowledgeWrite => "Agent-Wissen schreiben",
        Scope::StatsRead => "Statistik ansehen",
        Scope::Admin => "Verwaltung",
    }
}

fn redirect_with(uri: &str, params: &[(&str, &str)]) -> Response {
    let sep = if uri.contains('?') { '&' } else { '?' };
    let mut res = Redirect::to(&format!("{uri}{sep}{}", query(params))).into_response();
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

/// Prüft die Parameter. `Err(Response)` ist entweder eine Fehlerseite (Client/Redirect
/// unbekannt) oder eine Weiterleitung mit `error` an den Client.
async fn validate(st: &St, p: &AuthorizeParams) -> Result<(OAuthClient, AuthRequest), Response> {
    let Some(client_id) = p.client_id.as_deref() else {
        return Err(error_page(StatusCode::BAD_REQUEST, "client_id fehlt."));
    };
    let client = match resolve_client(st, client_id).await {
        Ok(c) => c,
        Err(e) => return Err(error_page(StatusCode::BAD_REQUEST, e.description())),
    };
    let Some(redirect_uri) = p.redirect_uri.as_deref() else {
        return Err(error_page(StatusCode::BAD_REQUEST, "redirect_uri fehlt."));
    };
    if !client.allows_redirect(redirect_uri) {
        return Err(error_page(
            StatusCode::BAD_REQUEST,
            "Diese Weiterleitungs-Adresse ist für den Client nicht registriert.",
        ));
    }
    let state = p.state.clone().unwrap_or_default();
    let fail = |e: &OAuthError| {
        let mut params = vec![
            ("error", e.code()),
            ("error_description", e.description()),
            ("iss", st.cfg.issuer.as_str()),
        ];
        if !state.is_empty() {
            params.push(("state", state.as_str()));
        }
        redirect_with(redirect_uri, &params)
    };
    if p.response_type.as_deref() != Some("code") {
        return Err(fail(&OAuthError::InvalidRequest(
            "response_type must be code".into(),
        )));
    }
    if let Some(r) = p.resource.as_deref()
        && r.trim_end_matches('/') != st.cfg.resource()
        && r.trim_end_matches('/') != st.cfg.issuer
    {
        return Err(fail(&OAuthError::InvalidRequest(format!(
            "unknown resource {r}"
        ))));
    }
    match st.service.check_authorize(
        &client,
        redirect_uri,
        p.code_challenge.as_deref(),
        p.code_challenge_method.as_deref(),
        p.scope.as_deref(),
        p.resource.as_deref(),
    ) {
        Ok(req) => Ok((client, req)),
        Err(e) => Err(fail(&e)),
    }
}

async fn session(st: &St, headers: &HeaderMap) -> Option<blossom_service::SessionAuth> {
    let token = read_cookie(headers, SESSION_COOKIE)?;
    let svc = st.service.clone();
    tokio::task::spawn_blocking(move || svc.authenticate_session(&token).ok())
        .await
        .ok()
        .flatten()
}

async fn authorize(
    State(st): State<St>,
    headers: HeaderMap,
    Query(p): Query<AuthorizeParams>,
) -> Response {
    let (client, req) = match validate(&st, &p).await {
        Ok(v) => v,
        Err(res) => return res,
    };
    let Some(sess) = session(&st, &headers).await else {
        if !st.cfg.google_login {
            return error_page(
                StatusCode::SERVICE_UNAVAILABLE,
                "Anmeldung ist nicht eingerichtet (Google-Login fehlt in secrets.toml).",
            );
        }
        let back = format!("/oauth/authorize?{}", serde_urlencoded_like(&p));
        return Redirect::to(&format!("/oauth/google/login?next={}", encode(&back)))
            .into_response();
    };

    let hidden: String = [
        ("response_type", p.response_type.as_deref()),
        ("client_id", p.client_id.as_deref()),
        ("redirect_uri", p.redirect_uri.as_deref()),
        ("scope", p.scope.as_deref()),
        ("state", p.state.as_deref()),
        ("code_challenge", p.code_challenge.as_deref()),
        ("code_challenge_method", p.code_challenge_method.as_deref()),
        ("resource", p.resource.as_deref()),
        ("csrf", Some(sess.csrf.as_str())),
    ]
    .iter()
    .filter_map(|(k, v)| {
        v.map(|v| format!(r#"<input type="hidden" name="{k}" value="{}">"#, escape(v)))
    })
    .collect();
    let scopes: String = req
        .scopes
        .iter()
        .map(|s| {
            format!(
                "<li>{} <small><code>{}</code></small></li>",
                scope_label(*s),
                s.as_str()
            )
        })
        .collect();
    let kind = match client.registration {
        Registration::Cimd => "verifiziert über Metadaten-Dokument",
        Registration::Dcr => "selbst registriert",
        Registration::Static => "fest eingerichtet",
    };
    let body = page(
        "Zugriff erlauben?",
        &format!(
            r#"<p><strong>{name}</strong> möchte auf dein Blossom zugreifen.</p>
<p><small>Weiterleitung an <code>{host}</code> · {kind}</small></p>
<ul>{scopes}</ul>
<form method="post" action="/oauth/authorize">{hidden}
<div class="row"><button class="no" name="decision" value="deny">Ablehnen</button>
<button class="ok" name="decision" value="allow">Erlauben</button></div></form>"#,
            name = escape(&client.name),
            host = escape(&OAuthClient::redirect_host(&req.redirect_uri)),
        ),
    );
    secure_html(StatusCode::OK, body)
}

/// Query-String aus den Parametern, für die Rückkehr nach dem Login.
fn serde_urlencoded_like(p: &AuthorizeParams) -> String {
    let pairs: Vec<(&str, &str)> = [
        ("response_type", &p.response_type),
        ("client_id", &p.client_id),
        ("redirect_uri", &p.redirect_uri),
        ("scope", &p.scope),
        ("state", &p.state),
        ("code_challenge", &p.code_challenge),
        ("code_challenge_method", &p.code_challenge_method),
        ("resource", &p.resource),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.as_deref().map(|v| (k, v)))
    .collect();
    query(&pairs)
}

async fn decide(State(st): State<St>, headers: HeaderMap, Form(d): Form<Decision>) -> Response {
    let Some(sess) = session(&st, &headers).await else {
        return error_page(
            StatusCode::UNAUTHORIZED,
            "Sitzung abgelaufen, bitte erneut verbinden.",
        );
    };
    if d.csrf != sess.csrf {
        return error_page(StatusCode::FORBIDDEN, "Ungültige Anfrage (CSRF).");
    }
    let (_, req) = match validate(&st, &d.params).await {
        Ok(v) => v,
        Err(res) => return res,
    };
    let state = d.params.state.clone().unwrap_or_default();
    let mut params: Vec<(&str, String)> = vec![("iss", st.cfg.issuer.clone())];
    if !state.is_empty() {
        params.push(("state", state));
    }
    if d.decision != "allow" {
        params.push(("error", "access_denied".into()));
    } else {
        let svc = st.service.clone();
        let actor = sess.actor.clone();
        let r = req.clone();
        match blocking(move || svc.approve_authorization(&actor, &r)).await {
            Ok(code) => params.push(("code", code)),
            Err(e) => params.push(("error", e.code().into())),
        }
    }
    let refs: Vec<(&str, &str)> = params.iter().map(|(k, v)| (*k, v.as_str())).collect();
    redirect_with(&req.redirect_uri, &refs)
}

// ---- Token und Widerruf --------------------------------------------------------

#[derive(Debug, Deserialize)]
struct TokenForm {
    grant_type: Option<String>,
    code: Option<String>,
    redirect_uri: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
    resource: Option<String>,
    token: Option<String>,
}

/// Client-Authentifizierung: `client_secret_basic` oder Felder im Body.
fn client_credentials(
    headers: &HeaderMap,
    f: &TokenForm,
) -> Result<(String, Option<String>), OAuthError> {
    if let Some(basic) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Basic "))
    {
        let decoded = STANDARD
            .decode(basic.trim())
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .ok_or_else(|| OAuthError::InvalidClient("malformed basic auth".into()))?;
        let (id, secret) = decoded
            .split_once(':')
            .ok_or_else(|| OAuthError::InvalidClient("malformed basic auth".into()))?;
        let unescape = |s: &str| crate::util::percent_decode(s).unwrap_or_else(|| s.to_owned());
        return Ok((unescape(id), Some(unescape(secret))));
    }
    let id = f
        .client_id
        .clone()
        .ok_or_else(|| OAuthError::InvalidClient("client_id required".into()))?;
    Ok((id, f.client_secret.clone()))
}

async fn token(State(st): State<St>, headers: HeaderMap, Form(f): Form<TokenForm>) -> Response {
    let (client_id, secret) = match client_credentials(&headers, &f) {
        Ok(c) => c,
        Err(e) => return oauth_error(&e),
    };
    let svc = st.service.clone();
    let result = match f.grant_type.as_deref() {
        Some("authorization_code") => {
            let (Some(code), Some(redirect_uri), Some(verifier)) =
                (f.code, f.redirect_uri, f.code_verifier)
            else {
                return oauth_error(&OAuthError::InvalidRequest(
                    "code, redirect_uri and code_verifier are required".into(),
                ));
            };
            let resource = f.resource;
            blocking(move || {
                svc.exchange_code(
                    &client_id,
                    secret.as_deref(),
                    &code,
                    &redirect_uri,
                    &verifier,
                    resource.as_deref(),
                )
            })
            .await
        }
        Some("refresh_token") => {
            let Some(refresh) = f.refresh_token else {
                return oauth_error(&OAuthError::InvalidRequest("refresh_token required".into()));
            };
            blocking(move || svc.refresh_token(&client_id, secret.as_deref(), &refresh)).await
        }
        _ => Err(OAuthError::UnsupportedGrantType),
    };
    match result {
        Ok(t) => no_store(Json(t)),
        Err(e) => oauth_error(&e),
    }
}

async fn revoke(State(st): State<St>, Form(f): Form<TokenForm>) -> Response {
    if let Some(token) = f.token {
        let svc = st.service.clone();
        if let Err(e) = blocking(move || svc.revoke_oauth_token(&token)).await {
            return oauth_error(&e);
        }
    }
    no_store(StatusCode::OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_guard() {
        for bad in [
            "https://localhost/x.json",
            "https://127.0.0.1/x.json",
            "https://[::1]/x.json",
            "https://printer.local/x.json",
            "https://intranet/x.json",
        ] {
            assert!(forbidden_host(bad), "{bad}");
        }
        assert!(!forbidden_host("https://claude.ai/oauth/client.json"));
    }

    #[test]
    fn escapes_html() {
        assert_eq!(
            escape(r#"<a href="x">&'"#),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }
}
