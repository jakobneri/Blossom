//! Google OpenID Connect, Authorization Code Flow mit PKCE.
//!
//! Das ID-Token kommt direkt per TLS vom Token-Endpunkt; laut OIDC Core 3.1.3.7 genügt dann
//! die TLS-Prüfung statt der Signaturprüfung. Geprüft werden iss, aud, exp und nonce.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use blossom_service::GoogleIdentity;
use serde::Deserialize;

use crate::util::query;

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];

#[derive(Debug)]
pub enum GoogleError {
    Http(String),
    Token(String),
    /// Refresh-Token widerrufen oder abgelaufen (`invalid_grant`): neu verbinden.
    Revoked,
}

impl std::fmt::Display for GoogleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(e) => write!(f, "google token request failed: {e}"),
            Self::Token(e) => write!(f, "invalid id token: {e}"),
            Self::Revoked => write!(f, "refresh token revoked or expired"),
        }
    }
}

impl std::error::Error for GoogleError {}

pub struct GoogleOidc {
    pub client_id: String,
    client_secret: String,
    pub redirect_uri: String,
    auth_url: String,
    token_url: String,
    agent: ureq::Agent,
}

impl std::fmt::Debug for GoogleOidc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleOidc")
            .field("client_id", &self.client_id)
            .field("redirect_uri", &self.redirect_uri)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    id_token: Option<String>,
    refresh_token: Option<String>,
}

const DRIVE_SCOPE: &str = "openid email https://www.googleapis.com/auth/drive.file";

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Flag {
    Bool(bool),
    Text(String),
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: Audience,
    exp: i64,
    sub: String,
    nonce: Option<String>,
    email: Option<String>,
    email_verified: Option<Flag>,
    name: Option<String>,
}

impl GoogleOidc {
    pub fn new(client_id: String, client_secret: String, redirect_uri: String) -> Self {
        Self::with_endpoints(
            client_id,
            client_secret,
            redirect_uri,
            AUTH_URL.into(),
            TOKEN_URL.into(),
        )
    }

    /// Endpunkte austauschbar für Tests.
    pub fn with_endpoints(
        client_id: String,
        client_secret: String,
        redirect_uri: String,
        auth_url: String,
        token_url: String,
    ) -> Self {
        let agent = crate::http_agent(Duration::from_secs(8));
        Self {
            client_id,
            client_secret,
            redirect_uri,
            auth_url,
            token_url,
            agent,
        }
    }

    pub fn authorize_url(&self, state: &str, nonce: &str, challenge: &str) -> String {
        format!(
            "{}?{}",
            self.auth_url,
            query(&[
                ("response_type", "code"),
                ("client_id", &self.client_id),
                ("redirect_uri", &self.redirect_uri),
                ("scope", "openid email profile"),
                ("state", state),
                ("nonce", nonce),
                ("code_challenge", challenge),
                ("code_challenge_method", "S256"),
                ("prompt", "select_account"),
            ])
        )
    }

    /// Einwilligung für das Backup: nur `drive.file` (Zugriff auf selbst angelegte Dateien),
    /// dauerhaft (`offline`); `consent` erzwingt einen Refresh-Token.
    pub fn backup_authorize_url(&self, state: &str, nonce: &str, challenge: &str) -> String {
        format!(
            "{}?{}",
            self.auth_url,
            query(&[
                ("response_type", "code"),
                ("client_id", &self.client_id),
                ("redirect_uri", &self.redirect_uri),
                ("scope", DRIVE_SCOPE),
                ("state", state),
                ("nonce", nonce),
                ("code_challenge", challenge),
                ("code_challenge_method", "S256"),
                ("access_type", "offline"),
                // Kontoauswahl unabhängig vom Login: das Backup darf in ein anderes Konto.
                ("prompt", "select_account consent"),
            ])
        )
    }

    fn token_request(&self, code: &str, verifier: &str) -> Result<TokenResponse, GoogleError> {
        let mut res = self
            .agent
            .post(&self.token_url)
            .send_form([
                ("grant_type", "authorization_code"),
                ("code", code),
                ("code_verifier", verifier),
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.client_secret.as_str()),
                ("redirect_uri", self.redirect_uri.as_str()),
            ])
            .map_err(|e| GoogleError::Http(e.to_string()))?;
        let status = res.status();
        let body = res
            .body_mut()
            .read_to_string()
            .map_err(|e| GoogleError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(GoogleError::Http(format!("status {status}: {body}")));
        }
        serde_json::from_str(&body).map_err(|e| GoogleError::Http(e.to_string()))
    }

    /// Tauscht den Code gegen ein ID-Token und prüft es. Blockierend.
    pub fn exchange(
        &self,
        code: &str,
        verifier: &str,
        nonce: &str,
        now_secs: i64,
    ) -> Result<GoogleIdentity, GoogleError> {
        let token = self.token_request(code, verifier)?;
        let id_token = token
            .id_token
            .ok_or_else(|| GoogleError::Token("no id_token".into()))?;
        self.verify(&id_token, nonce, now_secs)
    }

    /// Holt mit dem Refresh-Token ein frisches Access-Token (Antwort: Token, Gültigkeit in
    /// Sekunden). Blockierend.
    pub fn refresh_access_token(&self, refresh_token: &str) -> Result<(String, i64), GoogleError> {
        #[derive(Deserialize)]
        struct R {
            access_token: String,
            expires_in: Option<i64>,
        }
        let mut res = self
            .agent
            .post(&self.token_url)
            .send_form([
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.client_secret.as_str()),
            ])
            .map_err(|e| GoogleError::Http(e.to_string()))?;
        let status = res.status();
        let body = res
            .body_mut()
            .read_to_string()
            .map_err(|e| GoogleError::Http(e.to_string()))?;
        if !status.is_success() {
            if body.contains("invalid_grant") {
                return Err(GoogleError::Revoked);
            }
            return Err(GoogleError::Http(format!("status {status}: {body}")));
        }
        let r: R = serde_json::from_str(&body).map_err(|e| GoogleError::Http(e.to_string()))?;
        Ok((r.access_token, r.expires_in.unwrap_or(3600)))
    }

    /// Tauscht den Code der Backup-Einwilligung gegen Refresh-Token und E-Mail des
    /// gewählten Google-Kontos. Blockierend.
    pub fn exchange_backup(
        &self,
        code: &str,
        verifier: &str,
        nonce: &str,
        now_secs: i64,
    ) -> Result<(String, String), GoogleError> {
        let token = self.token_request(code, verifier)?;
        let refresh = token
            .refresh_token
            .ok_or_else(|| GoogleError::Token("no refresh_token".into()))?;
        let id_token = token
            .id_token
            .ok_or_else(|| GoogleError::Token("no id_token".into()))?;
        let identity = self.verify(&id_token, nonce, now_secs)?;
        Ok((refresh, identity.email))
    }

    fn verify(
        &self,
        id_token: &str,
        nonce: &str,
        now_secs: i64,
    ) -> Result<GoogleIdentity, GoogleError> {
        let bad = |m: &str| GoogleError::Token(m.to_owned());
        let payload = id_token.split('.').nth(1).ok_or_else(|| bad("not a JWT"))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(payload.trim_end_matches('='))
            .map_err(|_| bad("payload is not base64url"))?;
        let c: Claims =
            serde_json::from_slice(&bytes).map_err(|e| GoogleError::Token(e.to_string()))?;
        if !ISSUERS.contains(&c.iss.as_str()) {
            return Err(bad("wrong issuer"));
        }
        let aud_ok = match &c.aud {
            Audience::One(a) => *a == self.client_id,
            Audience::Many(v) => v.contains(&self.client_id),
        };
        if !aud_ok {
            return Err(bad("wrong audience"));
        }
        // 60 s Toleranz für Uhrabweichung.
        if c.exp + 60 < now_secs {
            return Err(bad("expired"));
        }
        if c.nonce.as_deref() != Some(nonce) {
            return Err(bad("nonce mismatch"));
        }
        let email = c.email.ok_or_else(|| bad("no email"))?;
        let email_verified = matches!(c.email_verified, Some(Flag::Bool(true)))
            || matches!(&c.email_verified, Some(Flag::Text(t)) if t == "true");
        Ok(GoogleIdentity {
            sub: c.sub,
            email,
            email_verified,
            name: c.name,
        })
    }
}

#[cfg(test)]
pub(crate) fn fake_id_token(claims: serde_json::Value) -> String {
    format!(
        "{}.{}.sig",
        URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256"}"#),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn oidc() -> GoogleOidc {
        GoogleOidc::new(
            "cid".into(),
            "secret".into(),
            "https://b.example/oauth/google/callback".into(),
        )
    }

    fn claims() -> serde_json::Value {
        json!({"iss": "https://accounts.google.com", "aud": "cid", "exp": 2000, "sub": "s1",
               "nonce": "n1", "email": "j@example.com", "email_verified": true, "name": "J"})
    }

    #[test]
    fn verifies_claims() {
        let id = oidc().verify(&fake_id_token(claims()), "n1", 1000).unwrap();
        assert_eq!(
            (id.sub.as_str(), id.email.as_str(), id.email_verified),
            ("s1", "j@example.com", true)
        );
    }

    #[test]
    fn rejects_bad_claims() {
        let o = oidc();
        let mut c = claims();
        c["aud"] = json!("other");
        assert!(o.verify(&fake_id_token(c), "n1", 1000).is_err());
        let mut c = claims();
        c["iss"] = json!("https://evil.example");
        assert!(o.verify(&fake_id_token(c), "n1", 1000).is_err());
        assert!(o.verify(&fake_id_token(claims()), "n2", 1000).is_err());
        assert!(o.verify(&fake_id_token(claims()), "n1", 5000).is_err());
        assert!(o.verify("garbage", "n1", 1000).is_err());
    }

    #[test]
    fn authorize_url_has_pkce_and_nonce() {
        let url = oidc().authorize_url("st", "no", "ch");
        assert!(url.starts_with(AUTH_URL));
        for part in [
            "state=st",
            "nonce=no",
            "code_challenge=ch",
            "code_challenge_method=S256",
            "scope=openid%20email%20profile",
        ] {
            assert!(url.contains(part), "{part}");
        }
    }
}
