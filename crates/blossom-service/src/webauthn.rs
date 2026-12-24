//! WebAuthn-Prüfung für Passkeys (Business B1/B5, `docs/plans/business-b5.md`).
//!
//! Bewusst klein: Passkeys sind hier nur ein Login-Faktor. Unterstützt wird ES256 (P-256),
//! das jeder Plattform-Authenticator kann. Die Attestierung wird nicht geprüft (Format
//! `none` und alle anderen werden akzeptiert, Vertrauen beim ersten Registrieren), denn
//! wir brauchen keine Aussage über das Gerät, nur den öffentlichen Schlüssel.
//! Geprüft werden bei jeder Registrierung und Anmeldung: Typ, Challenge, Origin,
//! RP-ID-Hash, User-Present-Flag, Signatur und der Signaturzähler.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use p256::ecdsa::{Signature, VerifyingKey, signature::Verifier};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum WebauthnError {
    #[error("malformed data")]
    Malformed,
    #[error("wrong ceremony type")]
    Type,
    #[error("challenge mismatch")]
    Challenge,
    #[error("origin mismatch")]
    Origin,
    #[error("relying party mismatch")]
    RpId,
    #[error("user presence missing")]
    Presence,
    /// Der Authenticator hat den Nutzer nicht verifiziert (PIN, Fingerabdruck, Gesicht).
    #[error("user verification missing")]
    Verification,
    #[error("unsupported key algorithm")]
    Algorithm,
    #[error("bad signature")]
    Signature,
    #[error("signature counter went backwards")]
    Counter,
}

type Result<T> = std::result::Result<T, WebauthnError>;

/// Öffentlicher Schlüssel einer neuen Registrierung.
#[derive(Debug, PartialEq, Eq)]
pub struct Registered {
    pub credential_id: Vec<u8>,
    /// SEC1, unkomprimiert (`04 || x || y`, 65 Byte).
    pub public_key: Vec<u8>,
    pub sign_count: u32,
}

#[derive(Deserialize)]
struct ClientData {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
}

pub fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

pub fn unb64(s: &str) -> Result<Vec<u8>> {
    B64.decode(s.trim().trim_end_matches('='))
        .map_err(|_| WebauthnError::Malformed)
}

fn check_client_data(json: &[u8], kind: &str, challenge: &[u8], origin: &str) -> Result<()> {
    let cd: ClientData = serde_json::from_slice(json).map_err(|_| WebauthnError::Malformed)?;
    if cd.kind != kind {
        return Err(WebauthnError::Type);
    }
    if unb64(&cd.challenge)? != challenge {
        return Err(WebauthnError::Challenge);
    }
    if cd.origin != origin {
        return Err(WebauthnError::Origin);
    }
    Ok(())
}

struct AuthData<'a> {
    flags: u8,
    sign_count: u32,
    rest: &'a [u8],
}

fn parse_auth_data<'a>(data: &'a [u8], rp_id: &str) -> Result<AuthData<'a>> {
    if data.len() < 37 {
        return Err(WebauthnError::Malformed);
    }
    if data[..32] != Sha256::digest(rp_id.as_bytes())[..] {
        return Err(WebauthnError::RpId);
    }
    let flags = data[32];
    if flags & 0x01 == 0 {
        return Err(WebauthnError::Presence);
    }
    // Der Passkey ersetzt das Passwort: Nutzerverifikation ist Pflicht, nicht nur Anwesenheit.
    if flags & 0x04 == 0 {
        return Err(WebauthnError::Verification);
    }
    Ok(AuthData {
        flags,
        sign_count: u32::from_be_bytes([data[33], data[34], data[35], data[36]]),
        rest: &data[37..],
    })
}

/// Prüft eine Registrierung (`navigator.credentials.create`).
pub fn verify_registration(
    client_data_json: &[u8],
    attestation_object: &[u8],
    challenge: &[u8],
    origin: &str,
    rp_id: &str,
) -> Result<Registered> {
    check_client_data(client_data_json, "webauthn.create", challenge, origin)?;
    let (att, _) = cbor::parse(attestation_object)?;
    let auth_data = att
        .get("authData")
        .and_then(cbor::Value::as_bytes)
        .ok_or(WebauthnError::Malformed)?;
    let ad = parse_auth_data(auth_data, rp_id)?;
    if ad.flags & 0x40 == 0 {
        return Err(WebauthnError::Malformed); // keine Credential-Daten
    }
    // aaguid (16) | Länge der ID (2) | ID | COSE-Schlüssel
    let rest = ad.rest;
    if rest.len() < 18 {
        return Err(WebauthnError::Malformed);
    }
    let id_len = usize::from(u16::from_be_bytes([rest[16], rest[17]]));
    if id_len == 0 || id_len > 1023 || rest.len() < 18 + id_len {
        return Err(WebauthnError::Malformed);
    }
    let credential_id = rest[18..18 + id_len].to_vec();
    let (key, _) = cbor::parse(&rest[18 + id_len..])?;
    // COSE: kty 2 (EC2), alg -7 (ES256), crv 1 (P-256), x, y
    let int = |k: i64| key.get_int(k).and_then(cbor::Value::as_int);
    if int(1) != Some(2) || int(3) != Some(-7) || int(-1) != Some(1) {
        return Err(WebauthnError::Algorithm);
    }
    let coord = |k: i64| {
        key.get_int(k)
            .and_then(cbor::Value::as_bytes)
            .filter(|b| b.len() == 32)
            .ok_or(WebauthnError::Malformed)
    };
    let mut public_key = vec![0x04];
    public_key.extend_from_slice(coord(-2)?);
    public_key.extend_from_slice(coord(-3)?);
    // Punkt auf der Kurve?
    VerifyingKey::from_sec1_bytes(&public_key).map_err(|_| WebauthnError::Malformed)?;
    Ok(Registered {
        credential_id,
        public_key,
        sign_count: ad.sign_count,
    })
}

/// Prüft eine Anmeldung (`navigator.credentials.get`). Gibt den neuen Zähler zurück.
#[allow(clippy::too_many_arguments)]
pub fn verify_assertion(
    client_data_json: &[u8],
    authenticator_data: &[u8],
    signature_der: &[u8],
    public_key: &[u8],
    stored_count: u32,
    challenge: &[u8],
    origin: &str,
    rp_id: &str,
) -> Result<u32> {
    check_client_data(client_data_json, "webauthn.get", challenge, origin)?;
    let ad = parse_auth_data(authenticator_data, rp_id)?;
    let key = VerifyingKey::from_sec1_bytes(public_key).map_err(|_| WebauthnError::Malformed)?;
    let sig = Signature::from_der(signature_der).map_err(|_| WebauthnError::Malformed)?;
    let mut signed = authenticator_data.to_vec();
    signed.extend_from_slice(&Sha256::digest(client_data_json));
    key.verify(&signed, &sig)
        .map_err(|_| WebauthnError::Signature)?;
    // Zähler: nur prüfen, wenn der Authenticator ihn nutzt (viele Passkeys melden immer 0).
    if (ad.sign_count != 0 || stored_count != 0) && ad.sign_count <= stored_count {
        return Err(WebauthnError::Counter);
    }
    Ok(ad.sign_count)
}

/// Kleiner CBOR-Leser: nur, was Attestierung und COSE-Schlüssel brauchen (feste Längen).
mod cbor {
    use super::{Result, WebauthnError};

    const MAX_DEPTH: u8 = 8;
    const MAX_ITEMS: u64 = 64;

    #[derive(Debug)]
    pub enum Value {
        Int(i64),
        Bytes(Vec<u8>),
        Text(String),
        Array,
        Map(Vec<(Value, Value)>),
        Other,
    }

    impl Value {
        pub fn as_bytes(&self) -> Option<&[u8]> {
            match self {
                Value::Bytes(b) => Some(b),
                _ => None,
            }
        }

        pub fn as_int(&self) -> Option<i64> {
            match self {
                Value::Int(i) => Some(*i),
                _ => None,
            }
        }

        pub fn get(&self, key: &str) -> Option<&Value> {
            match self {
                Value::Map(m) => m
                    .iter()
                    .find(|(k, _)| matches!(k, Value::Text(t) if t == key))
                    .map(|(_, v)| v),
                _ => None,
            }
        }

        pub fn get_int(&self, key: i64) -> Option<&Value> {
            match self {
                Value::Map(m) => m
                    .iter()
                    .find(|(k, _)| k.as_int() == Some(key))
                    .map(|(_, v)| v),
                _ => None,
            }
        }
    }

    /// Liest ein Element und gibt es mit der Zahl verbrauchter Bytes zurück.
    pub fn parse(data: &[u8]) -> Result<(Value, usize)> {
        let mut pos = 0;
        let v = item(data, &mut pos, 0)?;
        Ok((v, pos))
    }

    fn take<'a>(data: &'a [u8], pos: &mut usize, n: usize) -> Result<&'a [u8]> {
        let end = pos.checked_add(n).ok_or(WebauthnError::Malformed)?;
        let s = data.get(*pos..end).ok_or(WebauthnError::Malformed)?;
        *pos = end;
        Ok(s)
    }

    fn arg(data: &[u8], pos: &mut usize, info: u8) -> Result<u64> {
        Ok(match info {
            0..=23 => u64::from(info),
            24 => u64::from(take(data, pos, 1)?[0]),
            25 => u64::from(u16::from_be_bytes(take(data, pos, 2)?.try_into().unwrap())),
            26 => u64::from(u32::from_be_bytes(take(data, pos, 4)?.try_into().unwrap())),
            27 => u64::from_be_bytes(take(data, pos, 8)?.try_into().unwrap()),
            _ => return Err(WebauthnError::Malformed), // unbestimmte Längen gibt es hier nicht
        })
    }

    fn item(data: &[u8], pos: &mut usize, depth: u8) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err(WebauthnError::Malformed);
        }
        let head = take(data, pos, 1)?[0];
        let (major, info) = (head >> 5, head & 0x1f);
        let n = arg(data, pos, info)?;
        Ok(match major {
            0 => Value::Int(i64::try_from(n).map_err(|_| WebauthnError::Malformed)?),
            1 => Value::Int(-1 - i64::try_from(n).map_err(|_| WebauthnError::Malformed)?),
            2 | 3 => {
                let len = usize::try_from(n).map_err(|_| WebauthnError::Malformed)?;
                let bytes = take(data, pos, len)?;
                if major == 2 {
                    Value::Bytes(bytes.to_vec())
                } else {
                    Value::Text(
                        String::from_utf8(bytes.to_vec()).map_err(|_| WebauthnError::Malformed)?,
                    )
                }
            }
            4 | 5 => {
                if n > MAX_ITEMS {
                    return Err(WebauthnError::Malformed);
                }
                if major == 4 {
                    for _ in 0..n {
                        item(data, pos, depth + 1)?;
                    }
                    Value::Array
                } else {
                    let mut v = Vec::new();
                    for _ in 0..n {
                        let k = item(data, pos, depth + 1)?;
                        v.push((k, item(data, pos, depth + 1)?));
                    }
                    Value::Map(v)
                }
            }
            // Tags, einfache Werte, Gleitkomma: lesen, aber nicht auswerten.
            6 => item(data, pos, depth + 1)?,
            _ => Value::Other,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{SigningKey, signature::Signer};

    const ORIGIN: &str = "https://blossom.example.com";
    const RP: &str = "blossom.example.com";

    fn client_data(kind: &str, challenge: &[u8], origin: &str) -> Vec<u8> {
        serde_json::json!({"type": kind, "challenge": b64(challenge), "origin": origin})
            .to_string()
            .into_bytes()
    }

    fn cbor_bytes(b: &[u8]) -> Vec<u8> {
        let mut v = vec![0x58, b.len() as u8];
        v.extend_from_slice(b);
        v
    }

    fn cose_key(key: &SigningKey) -> Vec<u8> {
        let point = key.verifying_key().to_sec1_point(false);
        let mut v = vec![0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21];
        v.extend(cbor_bytes(point.x().unwrap()));
        v.push(0x22);
        v.extend(cbor_bytes(point.y().unwrap()));
        v
    }

    fn auth_data(rp: &str, flags: u8, count: u32, cred: Option<(&[u8], &SigningKey)>) -> Vec<u8> {
        let mut d = Sha256::digest(rp.as_bytes()).to_vec();
        d.push(flags);
        d.extend(count.to_be_bytes());
        if let Some((id, key)) = cred {
            d.extend([0u8; 16]);
            d.extend((id.len() as u16).to_be_bytes());
            d.extend(id);
            d.extend(cose_key(key));
        }
        d
    }

    fn attestation(auth: &[u8]) -> Vec<u8> {
        // {"fmt": "none", "attStmt": {}, "authData": h'..'}
        let mut v = vec![0xa3, 0x63];
        v.extend(b"fmt");
        v.extend([0x64]);
        v.extend(b"none");
        v.extend([0x67]);
        v.extend(b"attStmt");
        v.push(0xa0);
        v.extend([0x68]);
        v.extend(b"authData");
        v.extend([0x59]);
        v.extend((auth.len() as u16).to_be_bytes());
        v.extend(auth);
        v
    }

    fn key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32].into()).unwrap()
    }

    #[test]
    fn registers_and_authenticates() {
        let key = key();
        let chal = b"0123456789abcdef0123456789abcdef";
        let ad = auth_data(RP, 0x45, 0, Some((b"cred-id-1", &key)));
        let reg = verify_registration(
            &client_data("webauthn.create", chal, ORIGIN),
            &attestation(&ad),
            chal,
            ORIGIN,
            RP,
        )
        .unwrap();
        assert_eq!(reg.credential_id, b"cred-id-1");
        assert_eq!(reg.public_key.len(), 65);

        let chal2 = b"another-challenge-another-challenge";
        let cd = client_data("webauthn.get", chal2, ORIGIN);
        let ad = auth_data(RP, 0x05, 5, None);
        let mut signed = ad.clone();
        signed.extend(Sha256::digest(&cd));
        let sig: Signature = key.sign(&signed);
        let count = verify_assertion(
            &cd,
            &ad,
            sig.to_der().as_bytes(),
            &reg.public_key,
            0,
            chal2,
            ORIGIN,
            RP,
        )
        .unwrap();
        assert_eq!(count, 5);
        // Gleicher Zähler noch einmal: Replay.
        assert_eq!(
            verify_assertion(
                &cd,
                &ad,
                sig.to_der().as_bytes(),
                &reg.public_key,
                5,
                chal2,
                ORIGIN,
                RP
            ),
            Err(WebauthnError::Counter)
        );
    }

    #[test]
    fn rejects_wrong_challenge_origin_rp_type_and_signature() {
        let key = key();
        let chal = b"challenge-challenge-challenge-12";
        let ad = auth_data(RP, 0x45, 0, Some((b"id", &key)));
        let att = attestation(&ad);
        let ok = |cd: &[u8], att: &[u8], origin: &str, rp: &str| {
            verify_registration(cd, att, chal, origin, rp)
        };
        assert!(
            ok(
                &client_data("webauthn.create", chal, ORIGIN),
                &att,
                ORIGIN,
                RP
            )
            .is_ok()
        );
        assert_eq!(
            ok(
                &client_data("webauthn.create", b"other", ORIGIN),
                &att,
                ORIGIN,
                RP
            ),
            Err(WebauthnError::Challenge)
        );
        assert_eq!(
            ok(
                &client_data("webauthn.create", chal, "https://evil.example"),
                &att,
                ORIGIN,
                RP
            ),
            Err(WebauthnError::Origin)
        );
        assert_eq!(
            ok(&client_data("webauthn.get", chal, ORIGIN), &att, ORIGIN, RP),
            Err(WebauthnError::Type)
        );
        assert_eq!(
            ok(
                &client_data("webauthn.create", chal, ORIGIN),
                &att,
                ORIGIN,
                "evil.example"
            ),
            Err(WebauthnError::RpId)
        );
        // Ohne User-Present-Flag.
        let no_up = attestation(&auth_data(RP, 0x40, 0, Some((b"id", &key))));
        assert_eq!(
            ok(
                &client_data("webauthn.create", chal, ORIGIN),
                &no_up,
                ORIGIN,
                RP
            ),
            Err(WebauthnError::Presence)
        );
        // Ohne Nutzerverifikation (UP gesetzt, UV nicht).
        let no_uv = attestation(&auth_data(RP, 0x41, 0, Some((b"id", &key))));
        assert_eq!(
            ok(
                &client_data("webauthn.create", chal, ORIGIN),
                &no_uv,
                ORIGIN,
                RP
            ),
            Err(WebauthnError::Verification)
        );
        // Müll und abgeschnittene Daten.
        assert!(
            ok(
                &client_data("webauthn.create", chal, ORIGIN),
                &att[..20],
                ORIGIN,
                RP
            )
            .is_err()
        );
        assert!(verify_registration(b"{", &att, chal, ORIGIN, RP).is_err());

        // Falsche Signatur: anderer Schlüssel.
        let reg = ok(
            &client_data("webauthn.create", chal, ORIGIN),
            &att,
            ORIGIN,
            RP,
        )
        .unwrap();
        let cd = client_data("webauthn.get", chal, ORIGIN);
        let ad = auth_data(RP, 0x05, 1, None);
        let mut signed = ad.clone();
        signed.extend(Sha256::digest(&cd));
        let other = SigningKey::from_bytes(&[9u8; 32].into()).unwrap();
        let bad: Signature = other.sign(&signed);
        assert_eq!(
            verify_assertion(
                &cd,
                &ad,
                bad.to_der().as_bytes(),
                &reg.public_key,
                0,
                chal,
                ORIGIN,
                RP
            ),
            Err(WebauthnError::Signature)
        );
        // Daten nach dem Signieren verändert.
        let good: Signature = key.sign(&signed);
        let mut tampered = ad.clone();
        tampered[36] ^= 1;
        assert_eq!(
            verify_assertion(
                &cd,
                &tampered,
                good.to_der().as_bytes(),
                &reg.public_key,
                0,
                chal,
                ORIGIN,
                RP
            ),
            Err(WebauthnError::Signature)
        );
    }

    #[test]
    fn assertion_without_user_verification_is_rejected() {
        let key = SigningKey::from_bytes(&[7u8; 32].into()).unwrap();
        let chal = b"chal-uv";
        let cd = client_data("webauthn.get", chal, ORIGIN);
        let pk = key.verifying_key().to_sec1_point(false);
        let ad = auth_data(RP, 0x01, 1, None); // UP, aber kein UV
        let mut signed = ad.clone();
        signed.extend(Sha256::digest(&cd));
        let sig: Signature = key.sign(&signed);
        assert_eq!(
            verify_assertion(
                &cd,
                &ad,
                sig.to_der().as_bytes(),
                pk.as_bytes(),
                0,
                chal,
                ORIGIN,
                RP
            ),
            Err(WebauthnError::Verification)
        );
    }

    #[test]
    fn cbor_reader_is_bounded() {
        // Tief verschachtelte Arrays brechen ab, statt den Stack zu füllen.
        let deep = vec![0x81u8; 100];
        assert!(cbor::parse(&deep).is_err());
        // Riesige Längenangabe.
        assert!(cbor::parse(&[0x5b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]).is_err());
        assert!(cbor::parse(&[0x9b, 0, 0, 0, 0, 0, 0, 0xff, 0xff]).is_err());
    }
}
