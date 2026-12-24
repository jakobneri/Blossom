//! Passkey-Ablauf mit einem simulierten Authenticator (ES256).

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use blossom_service::{
    Error, PasskeyLoginFinish, PasskeyRegisterFinish, Service, Store,
    domain::{Actor, Scope, Source},
};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use sha2::{Digest, Sha256};

const ORIGIN: &str = "https://blossom.example.com";
const RP: &str = "blossom.example.com";

fn b64(b: &[u8]) -> String {
    B64.encode(b)
}

fn cbor_bytes(b: &[u8]) -> Vec<u8> {
    let mut v = vec![0x58, b.len() as u8];
    v.extend_from_slice(b);
    v
}

fn attestation(key: &SigningKey, cred_id: &[u8], count: u32) -> Vec<u8> {
    let point = key.verifying_key().to_sec1_point(false);
    let mut cose = vec![0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21];
    cose.extend(cbor_bytes(point.x().unwrap()));
    cose.push(0x22);
    cose.extend(cbor_bytes(point.y().unwrap()));
    let mut ad = Sha256::digest(RP.as_bytes()).to_vec();
    ad.push(0x45);
    ad.extend(count.to_be_bytes());
    ad.extend([0u8; 16]);
    ad.extend((cred_id.len() as u16).to_be_bytes());
    ad.extend(cred_id);
    ad.extend(cose);
    let mut v = vec![0xa3, 0x63];
    v.extend(b"fmt");
    v.push(0x64);
    v.extend(b"none");
    v.push(0x67);
    v.extend(b"attStmt");
    v.push(0xa0);
    v.push(0x68);
    v.extend(b"authData");
    v.push(0x59);
    v.extend((ad.len() as u16).to_be_bytes());
    v.extend(ad);
    v
}

fn client_data(kind: &str, challenge_b64: &str, origin: &str) -> Vec<u8> {
    serde_json::json!({"type": kind, "challenge": challenge_b64, "origin": origin})
        .to_string()
        .into_bytes()
}

fn assertion(key: &SigningKey, challenge_b64: &str, count: u32) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let cd = client_data("webauthn.get", challenge_b64, ORIGIN);
    let mut ad = Sha256::digest(RP.as_bytes()).to_vec();
    ad.push(0x05);
    ad.extend(count.to_be_bytes());
    let mut signed = ad.clone();
    signed.extend(Sha256::digest(&cd));
    let sig: Signature = key.sign(&signed);
    (cd, ad, sig.to_der().as_bytes().to_vec())
}

fn setup() -> (Service, Actor, Actor) {
    let svc = Service::new(Store::open_in_memory().unwrap());
    svc.set_public_url("https://blossom.example.com/");
    let mk = |svc: &Service, email: &str| Actor {
        owner_id: svc.ensure_owner(email).unwrap(),
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    let a = mk(&svc, "a@example.com");
    let b = mk(&svc, "b@example.com");
    (svc, a, b)
}

fn register(
    svc: &Service,
    actor: &Actor,
    key: &SigningKey,
    cred_id: &[u8],
) -> blossom_service::PasskeyInfo {
    let opts = svc.passkey_register_begin(actor).unwrap();
    assert_eq!(opts.public_key["rp"]["id"], RP);
    let challenge = opts.public_key["challenge"].as_str().unwrap().to_owned();
    svc.passkey_register_finish(
        actor,
        &PasskeyRegisterFinish {
            challenge_id: opts.challenge_id,
            name: Some("Handy".into()),
            client_data_json: b64(&client_data("webauthn.create", &challenge, ORIGIN)),
            attestation_object: b64(&attestation(key, cred_id, 0)),
        },
    )
    .unwrap()
}

#[test]
fn register_list_login_and_delete() {
    let (svc, alice, _) = setup();
    let key = SigningKey::from_bytes(&[3u8; 32].into()).unwrap();
    let info = register(&svc, &alice, &key, b"alice-phone");
    assert_eq!(info.name, "Handy");
    assert_eq!(svc.list_passkeys(&alice).unwrap().len(), 1);

    // Zweite Registrierung desselben Authenticators: Konflikt, kein Duplikat.
    let opts = svc.passkey_register_begin(&alice).unwrap();
    assert_eq!(
        opts.public_key["excludeCredentials"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Anmelden.
    let login = svc.passkey_login_begin().unwrap();
    let challenge = login.public_key["challenge"].as_str().unwrap().to_owned();
    let (cd, ad, sig) = assertion(&key, &challenge, 1);
    let req = PasskeyLoginFinish {
        challenge_id: login.challenge_id.clone(),
        credential_id: b64(b"alice-phone"),
        client_data_json: b64(&cd),
        authenticator_data: b64(&ad),
        signature: b64(&sig),
    };
    let (session, me) = svc.passkey_login_finish(&req).unwrap();
    assert_eq!(me.email, "a@example.com");
    assert!(svc.authenticate_session(&session.token).is_ok());
    assert!(svc.list_passkeys(&alice).unwrap()[0].last_used.is_some());

    // Dieselbe Challenge gilt nur einmal (Replay).
    assert!(matches!(
        svc.passkey_login_finish(&req),
        Err(Error::Unauthorized)
    ));

    // Löschen: danach geht die Anmeldung nicht mehr.
    svc.delete_passkey(&alice, info.id).unwrap();
    assert!(svc.list_passkeys(&alice).unwrap().is_empty());
    let login = svc.passkey_login_begin().unwrap();
    let challenge = login.public_key["challenge"].as_str().unwrap().to_owned();
    let (cd, ad, sig) = assertion(&key, &challenge, 2);
    let req = PasskeyLoginFinish {
        challenge_id: login.challenge_id,
        credential_id: b64(b"alice-phone"),
        client_data_json: b64(&cd),
        authenticator_data: b64(&ad),
        signature: b64(&sig),
    };
    assert!(matches!(
        svc.passkey_login_finish(&req),
        Err(Error::Unauthorized)
    ));
}

#[test]
fn rejects_foreign_challenges_wrong_keys_and_replayed_counters() {
    let (svc, alice, bob) = setup();
    let key = SigningKey::from_bytes(&[3u8; 32].into()).unwrap();
    register(&svc, &alice, &key, b"alice-phone");

    // Bob kann Alices Registrierungs-Challenge nicht abschließen.
    let opts = svc.passkey_register_begin(&alice).unwrap();
    let challenge = opts.public_key["challenge"].as_str().unwrap().to_owned();
    let other = SigningKey::from_bytes(&[4u8; 32].into()).unwrap();
    let steal = svc.passkey_register_finish(
        &bob,
        &PasskeyRegisterFinish {
            challenge_id: opts.challenge_id,
            name: None,
            client_data_json: b64(&client_data("webauthn.create", &challenge, ORIGIN)),
            attestation_object: b64(&attestation(&other, b"bob-key", 0)),
        },
    );
    assert!(matches!(steal, Err(Error::Unauthorized)));

    let finish = |challenge_id: String, key: &SigningKey, count: u32, challenge: &str| {
        let (cd, ad, sig) = assertion(key, challenge, count);
        svc.passkey_login_finish(&PasskeyLoginFinish {
            challenge_id,
            credential_id: b64(b"alice-phone"),
            client_data_json: b64(&cd),
            authenticator_data: b64(&ad),
            signature: b64(&sig),
        })
    };
    // Signatur mit fremdem Schlüssel.
    let l = svc.passkey_login_begin().unwrap();
    let c = l.public_key["challenge"].as_str().unwrap().to_owned();
    assert!(matches!(
        finish(l.challenge_id, &other, 1, &c),
        Err(Error::Unauthorized)
    ));
    // Richtiger Schlüssel, aber Challenge einer anderen Anfrage.
    let l1 = svc.passkey_login_begin().unwrap();
    let l2 = svc.passkey_login_begin().unwrap();
    let c2 = l2.public_key["challenge"].as_str().unwrap().to_owned();
    assert!(matches!(
        finish(l1.challenge_id, &key, 1, &c2),
        Err(Error::Unauthorized)
    ));
    // Gültig, dann derselbe Zähler noch einmal mit frischer Challenge: abgelehnt.
    let l = svc.passkey_login_begin().unwrap();
    let c = l.public_key["challenge"].as_str().unwrap().to_owned();
    assert!(finish(l.challenge_id, &key, 5, &c).is_ok());
    let l = svc.passkey_login_begin().unwrap();
    let c = l.public_key["challenge"].as_str().unwrap().to_owned();
    assert!(matches!(
        finish(l.challenge_id, &key, 5, &c),
        Err(Error::Unauthorized)
    ));
    // Unbekannte Challenge-ID.
    assert!(matches!(
        finish("nope".into(), &key, 9, &c),
        Err(Error::Unauthorized)
    ));
}

#[test]
fn passkeys_need_an_https_public_url() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    assert!(matches!(
        svc.passkey_login_begin(),
        Err(Error::Conflict { .. })
    ));
    svc.set_public_url("http://blossom.example.com");
    assert!(matches!(
        svc.passkey_login_begin(),
        Err(Error::Conflict { .. })
    ));
    svc.set_public_url("http://localhost:8081");
    assert!(svc.passkey_login_begin().is_ok());
}

#[test]
fn flooding_login_challenges_does_not_block_registration_or_login() {
    let (svc, alice, _) = setup();
    let first = svc.passkey_login_begin().unwrap().challenge_id;
    for _ in 0..1100 {
        svc.passkey_login_begin().unwrap();
    }
    // Registrierung und neue Anmeldungen gehen weiter; die älteste Anfrage ist verworfen.
    assert!(svc.passkey_register_begin(&alice).is_ok());
    assert!(svc.passkey_login_begin().is_ok());
    let key = SigningKey::from_bytes(&[3u8; 32].into()).unwrap();
    register(&svc, &alice, &key, b"alice-phone");
    let req = PasskeyLoginFinish {
        challenge_id: first,
        credential_id: b64(b"alice-phone"),
        client_data_json: b64(b"{}"),
        authenticator_data: b64(&[0u8; 37]),
        signature: b64(&[0u8; 8]),
    };
    assert!(matches!(
        svc.passkey_login_finish(&req),
        Err(Error::Unauthorized)
    ));
}
