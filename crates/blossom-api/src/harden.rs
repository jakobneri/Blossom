//! Härtung für alle Routen (Spec §11): Rate-Limits pro Client und IP, Sicherheits-Header.
//!
//! Bewusst ohne zusätzliche Abhängigkeit: ein Token-Bucket pro Schlüssel in einer
//! `HashMap` hinter einem `Mutex`. Buckets füllen sich beim nächsten Zugriff auf (kein
//! Timer, kein Hintergrund-Task); volle, alte Buckets fallen beim Aufräumen weg, das nur
//! läuft, wenn die Tabelle wächst.

use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::ErrorBody;

/// Einstellungen für [`layer`]. Raten in Anfragen pro Minute; der Burst entspricht einer
/// Minute, damit kurze Spitzen (Web-App lädt, Agent macht mehrere Aufrufe) durchgehen.
#[derive(Debug, Clone)]
pub struct HardenConfig {
    /// Alle Routen außer Anmeldung, pro Client (Bearer-Token) bzw. IP.
    pub requests_per_minute: u32,
    /// `/oauth/*` und Session-Routen, pro IP. Bremst Brute-Force und Registrier-Spam.
    pub auth_requests_per_minute: u32,
    /// Header mit der echten Client-IP hinter einem Proxy oder Tunnel, z. B.
    /// `CF-Connecting-IP`. Nur setzen, wenn der Port nicht direkt erreichbar ist,
    /// sonst kann jeder den Header fälschen.
    pub client_ip_header: Option<HeaderName>,
    /// `Strict-Transport-Security` senden (öffentliche URL ist https).
    pub hsts: bool,
}

impl Default for HardenConfig {
    fn default() -> Self {
        Self {
            requests_per_minute: 600,
            auth_requests_per_minute: 30,
            client_ip_header: None,
            hsts: false,
        }
    }
}

#[derive(Clone)]
pub struct Harden(Arc<Inner>);

struct Inner {
    config: HardenConfig,
    /// Aktuelle Limits (aus `config`, im Betrieb änderbar), 0 = aus.
    general: AtomicU32,
    auth: AtomicU32,
    hasher: RandomState,
    buckets: Mutex<HashMap<(Class, u64), Bucket>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Class {
    General,
    Auth,
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: f64,
    updated: Instant,
}

/// Ab dieser Größe wird aufgeräumt; begrenzt den Speicher auch bei vielen IPs.
const PRUNE_AT: usize = 4096;

impl Harden {
    pub fn new(config: HardenConfig) -> Self {
        Self(Arc::new(Inner {
            general: AtomicU32::new(config.requests_per_minute),
            auth: AtomicU32::new(config.auth_requests_per_minute),
            config,
            hasher: RandomState::new(),
            buckets: Mutex::new(HashMap::new()),
        }))
    }

    /// Ändert die Limits im Betrieb (Anfragen pro Minute, 0 = aus).
    pub fn set_limits(&self, requests_per_minute: u32, auth_requests_per_minute: u32) {
        self.0.general.store(requests_per_minute, Ordering::Relaxed);
        self.0
            .auth
            .store(auth_requests_per_minute, Ordering::Relaxed);
    }

    /// Zieht ein Token ab. `Err` enthält die Wartezeit bis zum nächsten Token.
    fn take(&self, class: Class, key: u64, now: Instant) -> Result<(), Duration> {
        let per_minute = match class {
            Class::General => self.0.general.load(Ordering::Relaxed),
            Class::Auth => self.0.auth.load(Ordering::Relaxed),
        };
        if per_minute == 0 {
            return Ok(()); // 0 = aus
        }
        let capacity = f64::from(per_minute);
        let per_sec = capacity / 60.0;
        let mut buckets = self.0.buckets.lock().unwrap_or_else(|e| e.into_inner());
        if buckets.len() >= PRUNE_AT {
            // Volle Buckets tragen keine Information mehr.
            let full_after = Duration::from_secs(60);
            buckets.retain(|_, b| now.duration_since(b.updated) < full_after);
        }
        let b = buckets.entry((class, key)).or_insert(Bucket {
            tokens: capacity,
            updated: now,
        });
        let elapsed = now.duration_since(b.updated).as_secs_f64();
        b.tokens = (b.tokens + elapsed * per_sec).min(capacity);
        b.updated = now;
        if b.tokens >= 1.0 {
            b.tokens -= 1.0;
            Ok(())
        } else {
            Err(Duration::from_secs_f64((1.0 - b.tokens) / per_sec))
        }
    }

    fn client_ip(&self, headers: &HeaderMap, peer: Option<IpAddr>) -> Option<IpAddr> {
        self.0
            .config
            .client_ip_header
            .as_ref()
            .and_then(|h| headers.get(h))
            .and_then(|v| v.to_str().ok())
            // X-Forwarded-For: der erste Eintrag ist der ursprüngliche Client.
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.trim().parse().ok())
            .or(peer)
    }

    fn hash(&self, bytes: &[u8]) -> u64 {
        self.0.hasher.hash_one(bytes)
    }
}

fn class_of(path: &str) -> Class {
    if path.starts_with("/oauth/")
        || path.starts_with("/api/v1/session")
        || path.starts_with("/api/v1/setup")
        || path.starts_with("/api/v1/invites")
    {
        Class::Auth
    } else {
        Class::General
    }
}

/// Middleware: Rate-Limit prüfen, Handler aufrufen, Sicherheits-Header ergänzen.
pub async fn layer(State(h): State<Harden>, req: Request, next: Next) -> Response {
    let class = class_of(req.uri().path());
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    let ip = h.client_ip(req.headers(), peer);
    // Agenten teilen sich oft eine IP (Cloud); ihr Token ist der bessere Schlüssel.
    // Ungültige Tokens landen so auch in eigenen Buckets, das Auth-Limit greift aber pro IP.
    let bearer = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let key = match (class, bearer) {
        (Class::General, Some(token)) => h.hash(token.as_bytes()),
        _ => match ip {
            Some(IpAddr::V4(ip)) => h.hash(&ip.octets()),
            // IPv6: pro /64, sonst rotiert ein Client einfach Adressen.
            Some(IpAddr::V6(ip)) => h.hash(&ip.octets()[..8]),
            None => 0,
        },
    };

    let mut res = match h.take(class, key, Instant::now()) {
        Ok(()) => next.run(req).await,
        Err(wait) => too_many(wait),
    };
    security_headers(res.headers_mut(), h.0.config.hsts);
    res
}

fn too_many(wait: Duration) -> Response {
    let secs = wait.as_secs().max(1);
    let mut res = (
        StatusCode::TOO_MANY_REQUESTS,
        axum::Json(ErrorBody {
            error: "rate_limited",
            message: format!("too many requests, retry in {secs} s"),
            current_version: None,
            candidates: None,
            conflicts: None,
            blocked_by: None,
            right: None,
            entries: None,
            conflicting_keys: None,
            max_bytes: None,
        }),
    )
        .into_response();
    res.headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from(secs));
    res
}

/// Setzt nur, was die Route nicht selbst gesetzt hat (z. B. die Consent-Seite ihre CSP).
fn security_headers(h: &mut HeaderMap, hsts: bool) {
    let defaults: [(HeaderName, &str); 5] = [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
    ];
    for (name, value) in defaults {
        if !h.contains_key(&name) {
            h.insert(name, HeaderValue::from_static(value));
        }
    }
    if hsts && !h.contains_key(header::STRICT_TRANSPORT_SECURITY) {
        h.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_change_at_runtime() {
        let h = Harden::new(HardenConfig {
            requests_per_minute: 1,
            ..Default::default()
        });
        let t0 = Instant::now();
        assert!(h.take(Class::General, 1, t0).is_ok());
        assert!(h.take(Class::General, 1, t0).is_err());
        h.set_limits(600, 30);
        // Neuer Bucket mit dem neuen Limit.
        assert!(h.take(Class::General, 2, t0).is_ok());
        assert!(h.take(Class::General, 2, t0).is_ok());
        h.set_limits(1, 1);
        assert!(h.take(Class::Auth, 3, t0).is_ok());
        assert!(h.take(Class::Auth, 3, t0).is_err());
    }

    #[test]
    fn bucket_refills_over_time() {
        let h = Harden::new(HardenConfig {
            requests_per_minute: 2,
            ..Default::default()
        });
        let t0 = Instant::now();
        assert!(h.take(Class::General, 1, t0).is_ok());
        assert!(h.take(Class::General, 1, t0).is_ok());
        let wait = h.take(Class::General, 1, t0).unwrap_err();
        assert!(wait <= Duration::from_secs(30) && wait > Duration::from_secs(29));
        // Anderer Schlüssel, eigener Bucket.
        assert!(h.take(Class::General, 2, t0).is_ok());
        assert!(
            h.take(Class::General, 1, t0 + Duration::from_secs(30))
                .is_ok()
        );
    }

    #[test]
    fn zero_disables() {
        let h = Harden::new(HardenConfig {
            auth_requests_per_minute: 0,
            ..Default::default()
        });
        for _ in 0..1000 {
            assert!(h.take(Class::Auth, 1, Instant::now()).is_ok());
        }
    }

    #[test]
    fn prunes_idle_buckets() {
        let h = Harden::new(HardenConfig::default());
        let t0 = Instant::now();
        for k in 0..PRUNE_AT as u64 {
            h.take(Class::General, k, t0).unwrap();
        }
        h.take(Class::General, u64::MAX, t0 + Duration::from_secs(61))
            .unwrap();
        assert_eq!(h.0.buckets.lock().unwrap().len(), 1);
    }

    #[test]
    fn ip_header_only_when_configured() {
        let mut headers = HeaderMap::new();
        headers.insert("cf-connecting-ip", HeaderValue::from_static("203.0.113.7"));
        let peer = Some(IpAddr::from([127, 0, 0, 1]));
        let off = Harden::new(HardenConfig::default());
        assert_eq!(off.client_ip(&headers, peer), peer);
        let on = Harden::new(HardenConfig {
            client_ip_header: Some(HeaderName::from_static("cf-connecting-ip")),
            ..Default::default()
        });
        assert_eq!(
            on.client_ip(&headers, peer),
            Some(IpAddr::from([203, 0, 113, 7]))
        );
    }
}
