//! Ausgehende Aufrufe an eine fremde Blossom-Instanz (ADR 0030, Business B5).
//!
//! Hier steckt der Schutz gegen SSRF: nur `https`, keine Zugangsdaten in der URL, kein Proxy
//! aus der Umgebung, keine Weiterleitungen, und die Adresse wird **beim Verbinden** geprüft
//! (eigener Resolver), nicht nur beim Eintragen. So hilft auch DNS-Rebinding nicht. Adressen
//! aus privaten, Loopback-, Link-Local- und anderen nicht öffentlichen Bereichen sind gesperrt.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    sync::Arc,
    time::Duration,
};

use ureq::unversioned::{
    resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
    transport::{DefaultConnector, NextTimeout},
};

use crate::source::SourceError;

/// Obergrenze für Antworten der fremden Instanz.
pub const MAX_RESPONSE_BYTES: u64 = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);

/// Ob die Adresse im öffentlichen Internet liegen darf.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || a == 0
        || (a == 100 && (64..=127).contains(&b)) // CGNAT 100.64/10
        || (a == 192 && b == 0 && c == 0) // 192.0.0.0/24
        || (a == 192 && b == 88 && c == 99) // 6to4-Relay 192.88.99.0/24
        || (a == 198 && (b == 18 || b == 19)) // Benchmarks 198.18/15
        || a >= 240) // reserviert 240/4
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    let s = ip.segments();
    // NAT64 (64:ff9b::/96) und 6to4 (2002::/16) tragen eine eingebettete IPv4-Adresse.
    if s[0] == 0x0064 && s[1] == 0xff9b && s[2..6] == [0; 4] {
        let v4 = Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8);
        return is_public_v4(v4);
    }
    if s[0] == 0x2002 {
        let v4 = Ipv4Addr::new((s[1] >> 8) as u8, s[1] as u8, (s[2] >> 8) as u8, s[2] as u8);
        return is_public_v4(v4);
    }
    // Erlaubnisliste: nur globale Unicast-Adressen 2000::/3, ohne Teredo (2001::/32),
    // Dokumentation (2001:db8::/32) und 3fff::/20. Alles andere (::/96, fec0::/10, 100::/64,
    // 64:ff9b:1::/48 usw.) bleibt gesperrt.
    (s[0] & 0xe000) == 0x2000
        && !(s[0] == 0x2001 && (s[1] == 0 || s[1] == 0x0db8))
        && !(s[0] == 0x3fff && s[1] < 0x1000)
}

/// Prüft die Adresse einer fremden Instanz und gibt ihre Grundform zurück
/// (`https://host[:port]`, ohne Pfad). `allow_local` erlaubt `http` und lokale Adressen und
/// gehört nur in Tests.
pub fn normalize_base_url(raw: &str, allow_local: bool) -> Result<String, SourceError> {
    let bad = |m: &str| SourceError(m.to_owned());
    let raw = raw.trim().trim_end_matches('/');
    if raw.len() > 253 || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(bad("invalid server URL"));
    }
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| bad("URL must start with https://"))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && !(allow_local && scheme == "http") {
        return Err(bad("only https:// servers can be connected"));
    }
    if rest.is_empty() || rest.contains(['/', '?', '#', '@', '\\']) {
        return Err(bad(
            "URL must be only the server address (no path, login or query)",
        ));
    }
    let uri: ureq::http::Uri = format!("{scheme}://{rest}")
        .parse()
        .map_err(|_| bad("invalid server URL"))?;
    let host = uri.host().ok_or_else(|| bad("invalid server URL"))?;
    if host.is_empty() {
        return Err(bad("invalid server URL"));
    }
    if !allow_local
        && let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>()
        && !is_public_ip(ip)
    {
        return Err(bad("this address is not public"));
    }
    if !allow_local && (host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost")) {
        return Err(bad("this address is not public"));
    }
    Ok(format!("{scheme}://{}", rest.to_ascii_lowercase()))
}

/// Prüft die Adresse eines Weck-Empfängers (Webhook): `https://host[:port]/pfad?query`, ohne
/// Zugangsdaten und Fragment. Der Host wird wie bei fremden Instanzen geprüft
/// ([`normalize_base_url`]); der Pfad darf beliebig sein. `allow_local` gehört nur in Tests.
pub fn normalize_hook_url(raw: &str, allow_local: bool) -> Result<String, SourceError> {
    let bad = |m: &str| SourceError(m.to_owned());
    let raw = raw.trim();
    if raw.len() > 512 || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(bad("invalid URL"));
    }
    if raw.contains('#') || raw.contains('\\') {
        return Err(bad("invalid URL"));
    }
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| bad("URL must start with https://"))?;
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(cut);
    let base = normalize_base_url(&format!("{scheme}://{authority}"), allow_local)?;
    Ok(format!("{base}{tail}"))
}

/// Schickt einen JSON-POST an `url` (schon durch [`normalize_hook_url`]) mit zusätzlichen
/// Headern und gibt den Status zurück. Kein Redirect, keine Cookies, keine Umgebungs-Proxys,
/// nur öffentliche Adressen; die Antwort wird nicht gelesen (höchstens 64 KiB verworfen).
pub fn post_json(
    url: &str,
    headers: &[(&str, String)],
    body: Vec<u8>,
    allow_local: bool,
) -> Result<u16, SourceError> {
    let err = |m: String| SourceError(m);
    let mut builder = ureq::http::Request::builder()
        .method("POST")
        .uri(url)
        .header("Content-Type", "application/json")
        .header("User-Agent", "blossomd");
    for (k, v) in headers {
        builder = builder.header(*k, v);
    }
    let request = builder
        .body(body)
        .map_err(|e| err(format!("invalid request: {e}")))?;
    let mut res = agent(allow_local)
        .run(request)
        .map_err(|e| err(format!("cannot reach the address: {e}")))?;
    let status = res.status().as_u16();
    let _ = res.body_mut().with_config().limit(64 * 1024).read_to_vec();
    Ok(status)
}

/// Löst Namen auf und lässt nur öffentliche Adressen durch. Weil `ureq` genau diese
/// Adressen verbindet, gibt es zwischen Prüfung und Verbindung keine zweite Namensauflösung.
#[derive(Debug)]
struct GuardedResolver {
    allow_local: bool,
}

impl Resolver for GuardedResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let all = DefaultResolver::default().resolve(uri, config, timeout)?;
        if self.allow_local {
            return Ok(all);
        }
        let mut out = self.empty();
        for addr in all.iter().filter(|a| is_public_ip(a.ip())) {
            out.push(*addr);
        }
        if out.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(out)
    }
}

fn agent(allow_local: bool) -> ureq::Agent {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        // Ein Proxy aus der Umgebung würde die Namensauflösung und damit die Prüfung umgehen.
        .proxy(None)
        .build();
    ureq::Agent::with_parts(
        config,
        DefaultConnector::new(),
        GuardedResolver { allow_local },
    )
}

/// Eine Anfrage an die fremde Instanz.
pub struct ForwardRequest<'a> {
    pub method: &'a str,
    /// Pfad ab `/api/v1`, schon geprüft, mit Query.
    pub path_and_query: &'a str,
    /// Slug des Team-Workspaces dort (`X-Workspace`).
    pub workspace: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub body: Vec<u8>,
}

pub struct ForwardResponse {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

/// Schickt die Anfrage mit dem Token an `base` (schon durch [`normalize_base_url`]).
/// Nur diese Header gehen hinaus, nie Cookies oder Header des Aufrufers.
pub fn forward(
    base: &str,
    token: &str,
    req: ForwardRequest<'_>,
    allow_local: bool,
) -> Result<ForwardResponse, SourceError> {
    let err = |m: String| SourceError(m);
    let mut builder = ureq::http::Request::builder()
        .method(req.method)
        .uri(format!("{base}/api/v1{}", req.path_and_query))
        .header("Authorization", format!("Bearer {token}"))
        .header("Accept", "application/json");
    if let Some(ws) = req.workspace {
        builder = builder.header("X-Workspace", ws);
    }
    if let Some(ct) = req.content_type {
        builder = builder.header("Content-Type", ct);
    }
    let request = builder
        .body(req.body)
        .map_err(|e| err(format!("invalid request: {e}")))?;
    let mut res = agent(allow_local)
        .run(request)
        .map_err(|e| err(format!("cannot reach server: {e}")))?;
    let status = res.status().as_u16();
    let content_type = res
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let body = res
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_vec()
        .map_err(|e| err(format!("unexpected answer: {e}")))?;
    Ok(ForwardResponse {
        status,
        content_type,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_urls_keep_their_path_but_not_unsafe_hosts() {
        assert_eq!(
            normalize_hook_url(" https://Hooks.Example.com/wake?a=1 ", false).unwrap(),
            "https://hooks.example.com/wake?a=1"
        );
        assert_eq!(
            normalize_hook_url("https://example.com", false).unwrap(),
            "https://example.com"
        );
        for bad in [
            "http://example.com/x",
            "https://user:pw@example.com/x",
            "https://example.com/x#frag",
            "https://127.0.0.1/x",
            "https://localhost/x",
            "https://[::1]/x",
            "https://10.0.0.1:8080/x",
            "https://example.com/a b",
            "example.com/x",
            "https://example.com@evil.test/x",
        ] {
            assert!(normalize_hook_url(bad, false).is_err(), "{bad}");
        }
        assert!(normalize_hook_url("http://127.0.0.1:9/x", true).is_ok());
    }

    #[test]
    fn blocks_non_public_addresses() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2002:0a00:0001::1",
            "::",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "1.1.1.1",
            "93.184.216.34",
            "2606:4700:4700::1111",
            "2a00:1450:4001::1",
        ] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn url_rules() {
        let ok = |u| normalize_base_url(u, false);
        assert_eq!(
            ok("https://Team.Example.com/").unwrap(),
            "https://team.example.com"
        );
        assert_eq!(
            ok("https://team.example.com:8443").unwrap(),
            "https://team.example.com:8443"
        );
        for bad in [
            "http://team.example.com",
            "https://127.0.0.1",
            "https://[::1]:8080",
            "https://localhost",
            "https://a.localhost",
            "https://user:pw@team.example.com",
            "https://team.example.com/api",
            "https://team.example.com?x=1",
            "https://169.254.169.254",
            "ftp://team.example.com",
            "team.example.com",
            "",
        ] {
            assert!(ok(bad).is_err(), "{bad}");
        }
        assert!(normalize_base_url("http://127.0.0.1:9", true).is_ok());
    }
}
