//! OAuth 2.1 Authorization Server für Agenten (Spec §11, MCP-Autorisierung):
//! Dynamic Client Registration (RFC 7591), Client ID Metadata Documents, Authorization Code
//! mit PKCE S256, Refresh-Token-Rotation mit Wiederverwendungs-Erkennung, Widerruf (RFC 7009).
//! HTTP und das Abrufen von Metadaten-Dokumenten liegen in `blossom-auth`.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use blossom_domain::{Actor, Id, Scope, Timestamp, now};
use blossom_store::{ClientRow, NewToken, OAuthClientRow};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    Error, Service,
    tokens::{format_scopes, hash_token, parse_scopes, random_token},
};

pub const ACCESS_TTL_MS: i64 = 60 * 60 * 1000;
pub const REFRESH_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const CODE_TTL_MS: i64 = 10 * 60 * 1000;
const MAX_DCR_CLIENTS: i64 = 500;
const MAX_REDIRECT_URIS: usize = 10;
const MAX_NAME_LEN: usize = 100;
/// Metadaten-Dokumente werden höchstens so lange aus der DB verwendet.
pub const CIMD_MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;

/// Scopes, die Agenten per OAuth bekommen können. `admin` nur über die Webapp/CLI.
pub const AGENT_SCOPES: [Scope; 4] = [
    Scope::NotesRead,
    Scope::NotesWrite,
    Scope::KnowledgeRead,
    Scope::KnowledgeWrite,
];

/// Scopes, die ein Client per OAuth anfordern darf: die Agent-Scopes plus `stats:read`,
/// das nur auf ausdrückliche Anfrage vergeben wird (Android-App, ADR 0007).
pub const OAUTH_SCOPES: [Scope; 5] = [
    Scope::NotesRead,
    Scope::NotesWrite,
    Scope::KnowledgeRead,
    Scope::KnowledgeWrite,
    Scope::StatsRead,
];

/// `software_id` (RFC 7591), mit der sich die Blossom-Android-App registriert. Ihre
/// Inhalte bekommen `source = android` statt `agent` (ADR 0007).
pub const ANDROID_SOFTWARE_ID: &str = "blossom-android";

/// Fehler im Sinne von RFC 6749 §5.2 / RFC 7591 §3.2.2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthError {
    InvalidRequest(String),
    InvalidClient(String),
    InvalidGrant(String),
    InvalidScope(String),
    InvalidRedirectUri(String),
    InvalidClientMetadata(String),
    UnsupportedGrantType,
    AccessDenied,
    ServerError,
}

impl OAuthError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidRequest(_) => "invalid_request",
            Self::InvalidClient(_) => "invalid_client",
            Self::InvalidGrant(_) => "invalid_grant",
            Self::InvalidScope(_) => "invalid_scope",
            Self::InvalidRedirectUri(_) => "invalid_redirect_uri",
            Self::InvalidClientMetadata(_) => "invalid_client_metadata",
            Self::UnsupportedGrantType => "unsupported_grant_type",
            Self::AccessDenied => "access_denied",
            Self::ServerError => "server_error",
        }
    }

    pub fn description(&self) -> &str {
        match self {
            Self::InvalidRequest(d)
            | Self::InvalidClient(d)
            | Self::InvalidGrant(d)
            | Self::InvalidScope(d)
            | Self::InvalidRedirectUri(d)
            | Self::InvalidClientMetadata(d) => d,
            Self::UnsupportedGrantType => "only authorization_code and refresh_token",
            Self::AccessDenied => "the user denied access",
            Self::ServerError => "internal error",
        }
    }
}

impl From<Error> for OAuthError {
    fn from(e: Error) -> Self {
        tracing::error!(error = %e, "oauth internal error");
        OAuthError::ServerError
    }
}

impl From<blossom_store::StoreError> for OAuthError {
    fn from(e: blossom_store::StoreError) -> Self {
        Error::from(e).into()
    }
}

type OResult<T> = std::result::Result<T, OAuthError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Registration {
    Dcr,
    Cimd,
    Static,
}

#[derive(Debug, Clone, Serialize)]
pub struct OAuthClient {
    pub client_id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub registration: Registration,
    pub confidential: bool,
    /// Registriert als Blossom-Android-App (`software_id`, ADR 0007).
    pub android: bool,
    pub updated_at: Timestamp,
}

impl OAuthClient {
    fn from_row(r: OAuthClientRow) -> Self {
        Self {
            redirect_uris: serde_json::from_str(&r.redirect_uris).unwrap_or_default(),
            registration: match r.registration.as_str() {
                "dcr" => Registration::Dcr,
                "cimd" => Registration::Cimd,
                _ => Registration::Static,
            },
            confidential: r.secret_hash.is_some(),
            android: r.registration == "dcr"
                && serde_json::from_str::<serde_json::Value>(&r.metadata).is_ok_and(|m| {
                    m.get("software_id").and_then(|v| v.as_str()) == Some(ANDROID_SOFTWARE_ID)
                }),
            updated_at: r.updated_at.unwrap_or(r.created_at),
            client_id: r.client_id,
            name: r.name,
        }
    }

    /// Exakter Vergleich; bei Loopback-Adressen ist der Port frei (RFC 8252 §7.3).
    pub fn allows_redirect(&self, uri: &str) -> bool {
        self.redirect_uris.iter().any(|r| redirect_matches(r, uri))
    }

    /// Host der Weiterleitung, für den Consent-Screen.
    pub fn redirect_host(uri: &str) -> String {
        split_uri(uri).map_or_else(|| uri.to_owned(), |u| u.host.to_owned())
    }
}

/// Anfrage nach RFC 7591.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DcrRequest {
    #[serde(default)]
    pub redirect_uris: Vec<String>,
    pub client_name: Option<String>,
    pub token_endpoint_auth_method: Option<String>,
    pub grant_types: Option<Vec<String>>,
    pub response_types: Option<Vec<String>>,
    pub scope: Option<String>,
    pub software_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DcrResponse {
    pub client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    pub client_id_issued_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_secret_expires_at: Option<i64>,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub token_endpoint_auth_method: String,
    pub grant_types: Vec<String>,
    pub response_types: Vec<String>,
}

/// Geprüfte Autorisierungsanfrage, bereit für den Consent-Screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthRequest {
    pub client_id: String,
    pub redirect_uri: String,
    pub scopes: Vec<Scope>,
    pub code_challenge: String,
    pub resource: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub refresh_token: String,
    pub scope: String,
}

struct UriParts<'a> {
    scheme: &'a str,
    host: &'a str,
    rest: &'a str,
}

fn split_uri(uri: &str) -> Option<UriParts<'_>> {
    let (scheme, after) = uri.split_once("://")?;
    let end = after.find(['/', '?']).unwrap_or(after.len());
    let (authority, rest) = after.split_at(end);
    if authority.contains('@') {
        return None;
    }
    // Port wird bewusst ignoriert (Loopback-Regel, Anzeige des Hosts).
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split_once(']')?.0
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    };
    Some(UriParts { scheme, host, rest })
}

fn is_loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn redirect_matches(registered: &str, presented: &str) -> bool {
    if registered == presented {
        return true;
    }
    match (split_uri(registered), split_uri(presented)) {
        (Some(r), Some(p)) => {
            r.scheme == "http"
                && p.scheme == "http"
                && is_loopback(r.host)
                && r.host == p.host
                && r.rest == p.rest
        }
        _ => false,
    }
}

/// Zulässige Weiterleitungen: HTTPS, HTTP nur auf Loopback, oder ein privates
/// App-Schema mit Punkt (RFC 8252 §7.1, z. B. `com.example.app:/cb`). Keine Fragmente.
pub fn validate_redirect_uri(uri: &str) -> OResult<()> {
    let bad = |m: &str| Err(OAuthError::InvalidRedirectUri(format!("{uri}: {m}")));
    if uri.contains('#') || uri.len() > 2000 || uri.chars().any(char::is_whitespace) {
        return bad("fragments, whitespace and very long URIs are not allowed");
    }
    if let Some(p) = split_uri(uri) {
        return match p.scheme {
            "https" if !p.host.is_empty() => Ok(()),
            "http" if is_loopback(p.host) => Ok(()),
            "http" => bad("plain http is only allowed for loopback"),
            s if s.contains('.') => Ok(()),
            _ => bad("unsupported scheme"),
        };
    }
    match uri.split_once(':') {
        Some((scheme, _))
            if scheme.contains('.')
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')) =>
        {
            Ok(())
        }
        _ => bad("not an absolute URI"),
    }
}

/// Client-IDs von Metadaten-Dokumenten: HTTPS-URL mit Pfad, ohne Fragment und Zugangsdaten.
pub fn is_cimd_client_id(client_id: &str) -> bool {
    split_uri(client_id).is_some_and(|u| {
        u.scheme == "https"
            && !u.host.is_empty()
            && u.rest.len() > 1
            && !client_id.contains('#')
            && !client_id.contains("/../")
            && !client_id.contains("/./")
    })
}

pub fn parse_requested_scopes(scope: Option<&str>) -> OResult<Vec<Scope>> {
    let raw = scope.map(str::trim).unwrap_or("");
    if raw.is_empty() {
        return Ok(AGENT_SCOPES.to_vec());
    }
    let mut out = Vec::new();
    for s in raw.split_whitespace() {
        // `offline_access` fordern manche Clients für Refresh-Tokens an; die gibt es ohnehin.
        if s == "offline_access" {
            continue;
        }
        let scope = Scope::parse(s)
            .filter(|sc| OAUTH_SCOPES.contains(sc))
            .ok_or_else(|| OAuthError::InvalidScope(format!("unknown scope {s}")))?;
        if !out.contains(&scope) {
            out.push(scope);
        }
    }
    if out.is_empty() {
        out = AGENT_SCOPES.to_vec();
    }
    Ok(out)
}

pub fn pkce_s256(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn valid_verifier(v: &str) -> bool {
    (43..=128).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

fn clean_name(name: Option<&str>, fallback: &str) -> String {
    let n: String = name
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_LEN)
        .collect();
    let n = n.trim();
    if n.is_empty() {
        fallback.to_owned()
    } else {
        n.to_owned()
    }
}

impl Service {
    pub fn oauth_client(&self, client_id: &str) -> Result<Option<OAuthClient>, Error> {
        Ok(self
            .store
            .read(|repo| repo.get_oauth_client(client_id))?
            .map(OAuthClient::from_row))
    }

    /// Dynamic Client Registration (RFC 7591). Öffentlich erreichbar, daher begrenzt.
    pub fn register_client(&self, req: DcrRequest) -> OResult<DcrResponse> {
        if req.redirect_uris.is_empty() || req.redirect_uris.len() > MAX_REDIRECT_URIS {
            return Err(OAuthError::InvalidRedirectUri(
                "1 to 10 redirect_uris required".into(),
            ));
        }
        for uri in &req.redirect_uris {
            validate_redirect_uri(uri)?;
        }
        if let Some(gt) = &req.grant_types
            && gt
                .iter()
                .any(|g| g != "authorization_code" && g != "refresh_token")
        {
            return Err(OAuthError::InvalidClientMetadata(
                "only authorization_code and refresh_token are supported".into(),
            ));
        }
        if let Some(rt) = &req.response_types
            && rt.iter().any(|r| r != "code")
        {
            return Err(OAuthError::InvalidClientMetadata(
                "only response_type code is supported".into(),
            ));
        }
        let method = req
            .token_endpoint_auth_method
            .clone()
            .unwrap_or_else(|| "none".into());
        let confidential = match method.as_str() {
            "none" => false,
            "client_secret_post" | "client_secret_basic" => true,
            other => {
                return Err(OAuthError::InvalidClientMetadata(format!(
                    "token_endpoint_auth_method {other} is not supported"
                )));
            }
        };
        let name = clean_name(req.client_name.as_deref(), "Unbenannter Client");
        let client_id = format!("dcr_{}", Id::new());
        let secret = if confidential {
            Some(random_token()?)
        } else {
            None
        };
        let ts = now();
        self.store.write(|repo| {
            if repo.count_oauth_clients("dcr")? >= MAX_DCR_CLIENTS {
                tracing::warn!("dynamic client registration limit reached");
                return Err(OAuthError::InvalidClientMetadata(
                    "registration limit reached".into(),
                ));
            }
            repo.upsert_oauth_client(&OAuthClientRow {
                client_id: client_id.clone(),
                registration: "dcr".into(),
                name: name.clone(),
                redirect_uris: serde_json::to_string(&req.redirect_uris)
                    .map_err(|_| OAuthError::ServerError)?,
                metadata: serde_json::json!({
                    "token_endpoint_auth_method": method,
                    "software_id": req.software_id,
                })
                .to_string(),
                secret_hash: secret.as_deref().map(|s| hash_token(s).to_vec()),
                created_at: ts,
                updated_at: Some(ts),
            })?;
            Ok(())
        })?;
        tracing::info!(%client_id, %name, "registered oauth client");
        Ok(DcrResponse {
            client_id,
            client_secret_expires_at: secret.as_ref().map(|_| 0),
            client_secret: secret,
            client_id_issued_at: ts / 1000,
            client_name: name,
            redirect_uris: req.redirect_uris,
            token_endpoint_auth_method: method,
            grant_types: vec!["authorization_code".into(), "refresh_token".into()],
            response_types: vec!["code".into()],
        })
    }

    /// Übernimmt ein geprüftes Client-ID-Metadaten-Dokument (Abruf in `blossom-auth`).
    pub fn upsert_cimd_client(
        &self,
        client_id: &str,
        name: Option<&str>,
        redirect_uris: &[String],
    ) -> OResult<OAuthClient> {
        if !is_cimd_client_id(client_id) {
            return Err(OAuthError::InvalidClient(
                "client_id is not an https URL with a path".into(),
            ));
        }
        if redirect_uris.is_empty() || redirect_uris.len() > MAX_REDIRECT_URIS {
            return Err(OAuthError::InvalidClient(
                "metadata needs 1 to 10 redirect_uris".into(),
            ));
        }
        for uri in redirect_uris {
            validate_redirect_uri(uri)
                .map_err(|e| OAuthError::InvalidClient(e.description().to_owned()))?;
        }
        let ts = now();
        let host = OAuthClient::redirect_host(client_id);
        let row = OAuthClientRow {
            client_id: client_id.to_owned(),
            registration: "cimd".into(),
            name: clean_name(name, &host),
            redirect_uris: serde_json::to_string(redirect_uris)
                .map_err(|_| OAuthError::ServerError)?,
            metadata: "{}".into(),
            secret_hash: None,
            created_at: ts,
            updated_at: Some(ts),
        };
        self.store.write(|repo| repo.upsert_oauth_client(&row))?;
        Ok(OAuthClient::from_row(row))
    }

    /// Prüft eine Autorisierungsanfrage, bevor der Consent-Screen erscheint. Fehler an
    /// `client_id`/`redirect_uri` dürfen nicht zurück an den Client geleitet werden.
    pub fn check_authorize(
        &self,
        client: &OAuthClient,
        redirect_uri: &str,
        code_challenge: Option<&str>,
        method: Option<&str>,
        scope: Option<&str>,
        resource: Option<&str>,
    ) -> OResult<AuthRequest> {
        if !client.allows_redirect(redirect_uri) {
            return Err(OAuthError::InvalidRedirectUri(
                "redirect_uri is not registered".into(),
            ));
        }
        let challenge = code_challenge
            .filter(|c| (43..=128).contains(&c.len()))
            .ok_or_else(|| OAuthError::InvalidRequest("code_challenge (S256) required".into()))?;
        if method != Some("S256") {
            return Err(OAuthError::InvalidRequest(
                "code_challenge_method must be S256".into(),
            ));
        }
        Ok(AuthRequest {
            client_id: client.client_id.clone(),
            redirect_uri: redirect_uri.to_owned(),
            scopes: parse_requested_scopes(scope)?,
            code_challenge: challenge.to_owned(),
            resource: resource.map(str::to_owned),
        })
    }

    /// Nach Zustimmung: Code ausstellen und den Agenten als verbundenen Client führen.
    pub fn approve_authorization(&self, actor: &Actor, req: &AuthRequest) -> OResult<String> {
        let client = self
            .oauth_client(&req.client_id)?
            .ok_or_else(|| OAuthError::InvalidClient("unknown client".into()))?;
        let code = random_token()?;
        let hash = hash_token(&code);
        let ts = now();
        let scopes = format_scopes(&req.scopes);
        self.store.write(|repo| {
            match repo.client_by_oauth(actor.owner_id, &client.client_id)? {
                Some(c) => repo.update_client_scopes(c.id, &scopes, &client.name)?,
                None => repo.insert_client(
                    actor.owner_id,
                    &ClientRow {
                        id: Id::new(),
                        name: client.name.clone(),
                        kind: if client.android { "android" } else { "agent" }.into(),
                        scopes: scopes.clone(),
                        oauth_client_id: Some(client.client_id.clone()),
                        created_at: ts,
                        last_seen: None,
                    },
                )?,
            }
            repo.insert_code(
                &hash,
                actor.owner_id,
                &client.client_id,
                &req.redirect_uri,
                &scopes,
                &req.code_challenge,
                req.resource.as_deref(),
                Id::new(),
                ts + CODE_TTL_MS,
            )?;
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "oauth.authorize",
                &format!("oauth_client:{}", client.client_id),
                ts,
            )?;
            Ok::<_, OAuthError>(())
        })?;
        Ok(code)
    }

    fn authenticate_client(&self, client_id: &str, secret: Option<&str>) -> OResult<OAuthClient> {
        let row = self
            .store
            .read(|repo| repo.get_oauth_client(client_id))?
            .ok_or_else(|| OAuthError::InvalidClient("unknown client".into()))?;
        if let Some(expected) = &row.secret_hash {
            let ok = secret.is_some_and(|s| hash_token(s).as_slice() == expected.as_slice());
            if !ok {
                return Err(OAuthError::InvalidClient(
                    "client authentication failed".into(),
                ));
            }
        }
        Ok(OAuthClient::from_row(row))
    }

    /// `grant_type=authorization_code`
    pub fn exchange_code(
        &self,
        client_id: &str,
        client_secret: Option<&str>,
        code: &str,
        redirect_uri: &str,
        verifier: &str,
        resource: Option<&str>,
    ) -> OResult<TokenResponse> {
        let client = self.authenticate_client(client_id, client_secret)?;
        let ts = now();
        let hash = hash_token(code);
        let row = self
            .store
            .write(|repo| repo.take_code(&hash, ts))?
            .ok_or_else(|| OAuthError::InvalidGrant("unknown code".into()))?;
        if row.used_at.is_some() {
            // Wiederverwendung: alles widerrufen, was aus diesem Code entstanden ist.
            if let Some(f) = row.family_id {
                self.store.write(|repo| repo.revoke_family(f, ts))?;
            }
            tracing::warn!(client_id, "authorization code reuse, tokens revoked");
            return Err(OAuthError::InvalidGrant("code already used".into()));
        }
        if row.expires_at < ts {
            return Err(OAuthError::InvalidGrant("code expired".into()));
        }
        if row.client_id != client.client_id {
            return Err(OAuthError::InvalidGrant(
                "code was issued to another client".into(),
            ));
        }
        if row.redirect_uri != redirect_uri {
            return Err(OAuthError::InvalidGrant("redirect_uri mismatch".into()));
        }
        if !valid_verifier(verifier) || pkce_s256(verifier) != row.code_challenge {
            return Err(OAuthError::InvalidGrant("PKCE verification failed".into()));
        }
        if let (Some(want), Some(got)) = (row.resource.as_deref(), resource)
            && want != got
        {
            return Err(OAuthError::InvalidGrant("resource mismatch".into()));
        }
        let family = row.family_id.unwrap_or_default();
        self.issue_pair(
            row.owner_id,
            &client.client_id,
            &row.scopes,
            family,
            row.resource.as_deref().or(resource),
        )
    }

    /// `grant_type=refresh_token` mit Rotation. Ein bereits benutztes Refresh-Token
    /// widerruft die ganze Familie (gestohlenes Token).
    pub fn refresh_token(
        &self,
        client_id: &str,
        client_secret: Option<&str>,
        refresh: &str,
    ) -> OResult<TokenResponse> {
        let client = self.authenticate_client(client_id, client_secret)?;
        let hash = hash_token(refresh);
        let ts = now();
        let row = self
            .store
            .read(|repo| repo.token_by_hash(&hash))?
            .filter(|r| r.kind == "refresh")
            .ok_or_else(|| OAuthError::InvalidGrant("unknown refresh token".into()))?;
        if row.oauth_client_id != client.client_id {
            return Err(OAuthError::InvalidGrant(
                "token was issued to another client".into(),
            ));
        }
        if row.revoked_at.is_some() {
            self.store
                .write(|repo| repo.revoke_family(row.family_id, ts))?;
            tracing::warn!(client_id, "refresh token reuse, family revoked");
            return Err(OAuthError::InvalidGrant(
                "refresh token already used".into(),
            ));
        }
        if row.expires_at < ts {
            return Err(OAuthError::InvalidGrant("refresh token expired".into()));
        }
        self.store.write(|repo| repo.revoke_token(&hash, ts))?;
        self.issue_pair(
            row.owner_id,
            &client.client_id,
            &row.scopes,
            row.family_id,
            None,
        )
    }

    /// RFC 7009. Unbekannte Tokens sind kein Fehler.
    pub fn revoke_oauth_token(&self, token: &str) -> OResult<()> {
        let hash = hash_token(token);
        let ts = now();
        self.store.write(|repo| {
            if let Some(row) = repo.token_by_hash(&hash)? {
                if row.kind == "refresh" {
                    repo.revoke_family(row.family_id, ts)?;
                } else {
                    repo.revoke_token(&hash, ts)?;
                }
            }
            Ok::<_, OAuthError>(())
        })
    }

    fn issue_pair(
        &self,
        owner: Id,
        client_id: &str,
        scopes: &str,
        family: Id,
        resource: Option<&str>,
    ) -> OResult<TokenResponse> {
        let access = random_token()?;
        let refresh = random_token()?;
        let ts = now();
        // Nur per OAuth vergebbare Scopes weitergeben, auch wenn die DB etwas anderes hält.
        let scopes = format_scopes(
            &parse_scopes(scopes)
                .into_iter()
                .filter(|s| OAUTH_SCOPES.contains(s))
                .collect::<Vec<_>>(),
        );
        self.store.write(|repo| {
            for (token, kind, ttl) in [
                (&access, "access", ACCESS_TTL_MS),
                (&refresh, "refresh", REFRESH_TTL_MS),
            ] {
                repo.insert_token(&NewToken {
                    hash: &hash_token(token),
                    owner_id: owner,
                    oauth_client_id: client_id,
                    kind,
                    scopes: &scopes,
                    family_id: family,
                    created_at: ts,
                    expires_at: ts + ttl,
                    resource,
                })?;
            }
            Ok::<_, OAuthError>(())
        })?;
        Ok(TokenResponse {
            access_token: access,
            token_type: "Bearer",
            expires_in: ACCESS_TTL_MS / 1000,
            refresh_token: refresh,
            scope: scopes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_rules() {
        for ok in [
            "https://claude.ai/api/mcp/auth_callback",
            "http://localhost:33418/callback",
            "http://127.0.0.1/cb",
            "http://[::1]:8080/cb",
            "com.example.app:/oauth",
        ] {
            assert!(validate_redirect_uri(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://evil.example/cb",
            "https://x.example/cb#frag",
            "javascript:alert(1)",
            "ftp://x",
            "/relative",
        ] {
            assert!(validate_redirect_uri(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn loopback_port_is_flexible() {
        assert!(redirect_matches(
            "http://127.0.0.1/callback",
            "http://127.0.0.1:51234/callback"
        ));
        assert!(redirect_matches(
            "http://localhost:3000/cb",
            "http://localhost:4000/cb"
        ));
        assert!(!redirect_matches(
            "http://localhost/cb",
            "http://localhost:4000/other"
        ));
        assert!(!redirect_matches(
            "https://a.example/cb",
            "https://a.example:444/cb"
        ));
        assert!(!redirect_matches(
            "http://localhost/cb",
            "http://127.0.0.1/cb"
        ));
    }

    #[test]
    fn cimd_ids() {
        assert!(is_cimd_client_id("https://claude.ai/oauth/client.json"));
        assert!(!is_cimd_client_id("https://claude.ai"));
        assert!(!is_cimd_client_id("https://claude.ai/"));
        assert!(!is_cimd_client_id("http://claude.ai/x.json"));
        assert!(!is_cimd_client_id("dcr_123"));
    }

    #[test]
    fn scopes() {
        assert_eq!(parse_requested_scopes(None).unwrap(), AGENT_SCOPES);
        assert_eq!(
            parse_requested_scopes(Some("notes:read offline_access")).unwrap(),
            [Scope::NotesRead]
        );
        assert_eq!(
            parse_requested_scopes(Some("notes:read stats:read")).unwrap(),
            [Scope::NotesRead, Scope::StatsRead]
        );
        assert!(parse_requested_scopes(Some("admin")).is_err());
        assert!(parse_requested_scopes(Some("root")).is_err());
    }

    #[test]
    fn pkce() {
        assert_eq!(
            pkce_s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
