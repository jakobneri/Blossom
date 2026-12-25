//! Wecker per Webhook (ADR 0031, Stufe 2): Auftrag ohne Text, Signatur, Zustellung, Besitzerrechte.

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    time::Duration,
};

use blossom_service::{
    ClientKind, Error, NewThread, RemoteConfig, Service, Store, WakeJob,
    domain::{Actor, Id, Scope, Source, WorkspaceRole},
    wake_signature,
};

fn user(svc: &Service, email: &str) -> Actor {
    Actor {
        owner_id: svc.ensure_owner(email).unwrap(),
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    }
}

/// Ein Empfänger, der genau eine Anfrage liest und mit 200 antwortet.
fn receiver() -> (String, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/wake?x=1", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = conn.read(&mut chunk).unwrap_or(0);
            buf.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&buf).to_string();
            if let Some(i) = text.find("\r\n\r\n") {
                let len = text[..i]
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if buf.len() >= i + 4 + len {
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
        tx.send(String::from_utf8_lossy(&buf).to_string()).unwrap();
    });
    (url, rx)
}

#[test]
fn the_signature_depends_on_secret_time_and_body() {
    let a = wake_signature("k", 5, b"abc");
    assert!(a.starts_with("sha256=") && a.len() == 7 + 64);
    assert_eq!(a, wake_signature("k", 5, b"abc"));
    assert_ne!(a, wake_signature("k", 6, b"abc"));
    assert_ne!(a, wake_signature("k", 5, b"abd"));
    assert_ne!(a, wake_signature("j", 5, b"abc"));
}

#[test]
fn a_confirmed_call_reaches_the_hook_without_text_and_signed() {
    let (job_tx, job_rx) = mpsc::channel::<WakeJob>();
    let svc = Service::new(Store::open_in_memory().unwrap())
        .with_remote(RemoteConfig::new([7u8; 32]).allow_local_for_tests())
        .with_wake_worker(move |job| job_tx.send(job).is_ok());
    let anna = user(&svc, "anna@example.com");
    let bob = user(&svc, "bob@example.com");
    let team = svc.create_team(&anna, "Labor").unwrap();
    svc.set_member(&anna, team.id, "bob@example.com", WorkspaceRole::Member)
        .unwrap();
    let (client, token) = svc
        .create_api_token(
            anna.owner_id,
            "Claude",
            ClientKind::Agent,
            &[Scope::NotesRead, Scope::NotesWrite],
        )
        .unwrap();
    svc.set_client_workspaces(&anna, client.id, &[team.id])
        .unwrap();
    let _ = svc.authenticate(&token).unwrap();

    // Nur der Besitzer trägt die Adresse ein, und nur eine öffentliche (hier: lokal erlaubt für den Test).
    let (url, got) = receiver();
    assert!(matches!(
        svc.set_wake_hook(&bob, client.id, &url),
        Err(Error::NotFound)
    ));
    let created = svc.set_wake_hook(&anna, client.id, &url).unwrap();
    assert_eq!(created.secret.len(), 64);
    let list = svc.list_wake_settings(&anna).unwrap();
    assert_eq!(list[0].hook_url.as_deref(), Some(url.as_str()));

    // Bob ruft: wartet auf Anna, noch kein Auftrag.
    let t = svc
        .create_thread(
            &bob,
            Some(&team.slug),
            NewThread {
                title: "Geheim: Reifen".into(),
                body_md: Some("GEHEIMER AUFTRAGSTEXT".into()),
                call: vec![client.id],
            },
        )
        .unwrap();
    assert!(job_rx.try_recv().is_err());
    // Anna bestätigt: jetzt entsteht der Auftrag, ohne Titel und Text.
    let req = svc.list_call_requests(&anna).unwrap();
    svc.decide_call(&anna, req[0].id, true).unwrap();
    let job = job_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let body = String::from_utf8(job.payload.clone()).unwrap();
    assert!(
        !body.contains("GEHEIM") && !body.contains("Reifen"),
        "{body}"
    );
    assert!(body.contains(&t.thread.id.to_string()));
    assert_eq!(job.secret, created.secret);

    svc.deliver_wake(&job).unwrap();
    let raw = got.recv_timeout(Duration::from_secs(5)).unwrap();
    let lower = raw.to_ascii_lowercase();
    assert!(raw.starts_with("POST /wake?x=1 HTTP/1.1"), "{raw}");
    let ts: i64 = lower
        .lines()
        .find_map(|l| l.strip_prefix("x-blossom-timestamp: "))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let sig = lower
        .lines()
        .find_map(|l| l.strip_prefix("x-blossom-signature: "))
        .unwrap()
        .trim()
        .to_owned();
    assert_eq!(sig, wake_signature(&job.secret, ts, &job.payload));
    assert!(lower.contains("x-blossom-event: thread.call"));

    svc.record_wake(job.call_id, true, 1).unwrap();
    let d = svc
        .get_thread(&anna, Some(&team.slug), t.thread.id, None)
        .unwrap();
    assert_eq!(d.calls[0].wake.as_deref(), Some("sent"));

    // Ein Ruf des Besitzers selbst weckt sofort; ohne Adresse passiert nichts.
    svc.clear_wake_hook(&anna, client.id).unwrap();
    svc.create_thread(
        &anna,
        Some(&team.slug),
        NewThread {
            title: "x".into(),
            body_md: Some("y".into()),
            call: vec![client.id],
        },
    )
    .unwrap();
    assert!(job_rx.try_recv().is_err());
    let _: Id = client.id;
}

#[test]
fn hooks_need_a_key_file_and_a_public_https_address() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let anna = user(&svc, "anna@example.com");
    let (client, _) = svc
        .create_api_token(
            anna.owner_id,
            "Claude",
            ClientKind::Agent,
            &[Scope::NotesRead],
        )
        .unwrap();
    // Ohne Schlüsseldatei gibt es keine Wecker.
    assert!(matches!(
        svc.set_wake_hook(&anna, client.id, "https://example.com/x"),
        Err(Error::ReadOnly)
    ));
    let svc =
        Service::new(Store::open_in_memory().unwrap()).with_remote(RemoteConfig::new([7u8; 32]));
    let anna = user(&svc, "anna@example.com");
    let (client, _) = svc
        .create_api_token(
            anna.owner_id,
            "Claude",
            ClientKind::Agent,
            &[Scope::NotesRead],
        )
        .unwrap();
    for bad in [
        "http://example.com/x",
        "https://127.0.0.1/x",
        "https://localhost/x",
        "https://10.0.0.5/x",
        "https://u:p@example.com/x",
        "ftp://example.com/x",
    ] {
        assert!(
            matches!(
                svc.set_wake_hook(&anna, client.id, bad),
                Err(Error::Validation(_))
            ),
            "{bad}"
        );
    }
    assert!(
        svc.set_wake_hook(&anna, client.id, "https://example.com/hook")
            .is_ok()
    );
}

#[test]
fn revoked_or_ungranted_agents_and_a_full_queue_send_nothing() {
    let (job_tx, job_rx) = mpsc::channel::<WakeJob>();
    let full = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let f2 = full.clone();
    let svc = Service::new(Store::open_in_memory().unwrap())
        .with_remote(RemoteConfig::new([7u8; 32]).allow_local_for_tests())
        .with_wake_worker(move |job| {
            !f2.load(std::sync::atomic::Ordering::SeqCst) && job_tx.send(job).is_ok()
        });
    let anna = user(&svc, "anna2@example.com");
    let team = svc.create_team(&anna, "Labor").unwrap();
    let (client, _) = svc
        .create_api_token(
            anna.owner_id,
            "Claude",
            ClientKind::Agent,
            &[Scope::NotesRead, Scope::NotesWrite],
        )
        .unwrap();
    svc.set_client_workspaces(&anna, client.id, &[team.id])
        .unwrap();
    let (url, _got) = receiver();
    svc.set_wake_hook(&anna, client.id, &url).unwrap();
    let call = |title: &str| {
        svc.create_thread(
            &anna,
            Some(&team.slug),
            NewThread {
                title: title.into(),
                body_md: Some("y".into()),
                call: vec![client.id],
            },
        )
        .unwrap()
    };

    // Volle Warteschlange: kein Auftrag, der Ruf zeigt „failed“.
    full.store(true, std::sync::atomic::Ordering::SeqCst);
    let t = call("voll");
    assert!(job_rx.try_recv().is_err());
    let d = svc
        .get_thread(&anna, Some(&team.slug), t.thread.id, None)
        .unwrap();
    assert_eq!(d.calls[0].wake.as_deref(), Some("failed"));
    full.store(false, std::sync::atomic::Ordering::SeqCst);

    // Freigabe nach dem Ruf entzogen: die Bestätigung weckt nicht mehr.
    let bob = user(&svc, "bob2@example.com");
    svc.set_member(&anna, team.id, "bob2@example.com", WorkspaceRole::Member)
        .unwrap();
    svc.create_thread(
        &bob,
        Some(&team.slug),
        NewThread {
            title: "wartet".into(),
            body_md: Some("y".into()),
            call: vec![client.id],
        },
    )
    .unwrap();
    svc.set_client_workspaces(&anna, client.id, &[]).unwrap();
    let req = svc.list_call_requests(&anna).unwrap();
    svc.decide_call(&anna, req[0].id, true).unwrap();
    assert!(job_rx.try_recv().is_err());

    // Widerruf löscht die Adresse.
    svc.set_client_workspaces(&anna, client.id, &[team.id])
        .unwrap();
    svc.revoke_client(&anna, client.id).unwrap();
    let list = svc.list_wake_settings(&anna).unwrap();
    assert!(list.iter().all(|w| w.hook_url.is_none()));
}
