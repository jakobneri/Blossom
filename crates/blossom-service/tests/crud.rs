use blossom_service::{
    Error, KnowledgeQuery, NoteQuery, Service, Store,
    domain::{
        Actor, Id, KnowledgeKind, KnowledgePatch, NewKnowledge, NewNote, NotePatch, Scope, Source,
    },
};

fn setup() -> (Service, Actor) {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let owner = svc.ensure_owner("Jakob@Example.com").unwrap();
    assert_eq!(svc.ensure_owner("jakob@example.com").unwrap(), owner);
    let actor = Actor {
        owner_id: owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    (svc, actor)
}

fn note(title: &str, path: Option<&str>) -> NewNote {
    NewNote {
        title: title.into(),
        path: path.map(Into::into),
        body_md: format!("# {title}"),
        tags: vec!["#Idee".into()],
        ..NewNote::default()
    }
}

#[test]
fn create_paths_and_collisions() {
    let (svc, a) = setup();
    let n1 = svc.create_note(&a, note("Idee", None)).unwrap();
    assert_eq!(n1.path.as_str(), "Inbox/Idee.md");
    assert_eq!(n1.version, 1);
    assert_eq!(n1.tags, ["idee"]);
    // Abgeleiteter Pfad weicht aus.
    let n2 = svc.create_note(&a, note("Idee", None)).unwrap();
    assert_eq!(n2.path.as_str(), "Inbox/Idee (2).md");
    // Expliziter Pfad: Konflikt.
    let err = svc
        .create_note(&a, note("X", Some("Inbox/Idee.md")))
        .unwrap_err();
    assert!(matches!(err, Error::Conflict { .. }));
    // Ordner mit Slash.
    let n3 = svc
        .create_note(&a, note("Plan", Some("Projekte/Blossom/")))
        .unwrap();
    assert_eq!(n3.path.as_str(), "Projekte/Blossom/Plan.md");
    assert_eq!(
        svc.get_note_by_path(&a, "Projekte/Blossom/Plan.md")
            .unwrap()
            .id,
        n3.id
    );
}

#[test]
fn client_ids_are_idempotent() {
    let (svc, a) = setup();
    let id = Id::new();
    let mut input = note("Offline", None);
    input.id = Some(id);
    let first = svc.create_note(&a, input.clone()).unwrap();
    let again = svc.create_note(&a, input).unwrap();
    assert_eq!(first, again);
    assert_eq!(svc.list_notes(&a, &NoteQuery::default()).unwrap().len(), 1);
}

#[test]
fn optimistic_locking_revisions_and_audit() {
    let (svc, a) = setup();
    let n = svc.create_note(&a, note("Idee", None)).unwrap();
    let patch = |version, body: &str| NotePatch {
        version: Some(version),
        body_md: Some(body.into()),
        ..NotePatch::default()
    };
    let n = svc.update_note(&a, n.id, patch(1, "zwei")).unwrap();
    assert_eq!(n.version, 2);
    match svc.update_note(&a, n.id, patch(1, "veraltet")).unwrap_err() {
        Error::Conflict {
            current_version, ..
        } => assert_eq!(current_version, Some(2)),
        e => panic!("{e:?}"),
    }
    // Unveränderter Patch erzeugt keine neue Version.
    assert_eq!(
        svc.update_note(&a, n.id, patch(2, "zwei")).unwrap().version,
        2
    );

    let revs = svc.note_revisions(&a, n.id).unwrap();
    assert_eq!(revs.iter().map(|r| r.version).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(revs[1].snapshot.body_md, "# Idee");

    let n = svc.restore_note(&a, n.id, 1, Some(2)).unwrap();
    assert_eq!((n.version, n.body_md.as_str()), (3, "# Idee"));

    let actions: Vec<_> = svc
        .list_audit(&a, None, None)
        .unwrap()
        .into_iter()
        .map(|e| e.action)
        .collect();
    assert_eq!(
        actions,
        ["note.restore", "note.update", "note.create", "user.create"]
    );
}

#[test]
fn soft_delete_frees_path_and_restore_respects_it() {
    let (svc, a) = setup();
    let n = svc.create_note(&a, note("Idee", None)).unwrap();
    let deleted = svc.delete_note(&a, n.id, Some(1)).unwrap();
    assert!(deleted.deleted_at.is_some());
    assert_eq!(svc.delete_note(&a, n.id, None).unwrap().version, 2);
    assert!(
        svc.list_notes(&a, &NoteQuery::default())
            .unwrap()
            .is_empty()
    );
    let q = NoteQuery {
        include_deleted: true,
        ..NoteQuery::default()
    };
    assert_eq!(svc.list_notes(&a, &q).unwrap().len(), 1);
    // Bearbeiten gelöschter Notizen ist ein Konflikt.
    assert!(matches!(
        svc.update_note(
            &a,
            n.id,
            NotePatch {
                title: Some("x".into()),
                ..NotePatch::default()
            }
        ),
        Err(Error::Conflict { .. })
    ));

    // Pfad ist frei; Wiederherstellen kollidiert dann.
    let other = svc.create_note(&a, note("Idee", None)).unwrap();
    assert_eq!(other.path.as_str(), "Inbox/Idee.md");
    assert!(matches!(
        svc.restore_note(&a, n.id, 1, None),
        Err(Error::Conflict { .. })
    ));
    svc.move_note(&a, other.id, "Archiv/Idee.md", None).unwrap();
    let restored = svc.restore_note(&a, n.id, 1, None).unwrap();
    assert!(restored.deleted_at.is_none());
    assert_eq!(restored.path.as_str(), "Inbox/Idee.md");
}

#[test]
fn folders() {
    let (svc, a) = setup();
    for (t, p) in [
        ("a", "Projekte/Blossom/"),
        ("b", "Projekte/Blossom/"),
        ("c", "Projekte/"),
        ("d", "Wurzel.md"),
    ] {
        svc.create_note(&a, note(t, Some(p))).unwrap();
    }
    svc.create_folder(&a, "Leer/Unter").unwrap();
    let tree = svc.folder_tree(&a).unwrap();
    let summary: Vec<_> = tree
        .iter()
        .map(|f| (f.path.as_str(), f.notes, f.notes_total))
        .collect();
    assert_eq!(
        summary,
        [
            ("Leer", 0, 0),
            ("Leer/Unter", 0, 0),
            ("Projekte", 1, 3),
            ("Projekte/Blossom", 2, 2)
        ]
    );

    let root = svc.list_folder(&a, "").unwrap();
    assert_eq!(root.notes.len(), 1);
    assert_eq!(root.folders.len(), 2);
    let p = svc.list_folder(&a, "Projekte/").unwrap();
    assert_eq!(p.notes.len(), 1);
    assert_eq!(p.folders[0].path.as_str(), "Projekte/Blossom");

    let q = NoteQuery {
        folder: Some("Projekte".into()),
        recursive: true,
        tag: Some("#IDEE".into()),
        ..NoteQuery::default()
    };
    assert_eq!(svc.list_notes(&a, &q).unwrap().len(), 3);

    assert!(matches!(
        svc.delete_folder(&a, "Projekte"),
        Err(Error::Conflict { .. })
    ));
    svc.delete_folder(&a, "Leer/Unter").unwrap();
    assert!(matches!(
        svc.delete_folder(&a, "Leer/Unter"),
        Err(Error::NotFound)
    ));
}

#[test]
fn like_wildcards_in_folder_names_are_literal() {
    let (svc, a) = setup();
    svc.create_note(&a, note("x", Some("a_b/"))).unwrap();
    svc.create_note(&a, note("y", Some("axb/"))).unwrap();
    let q = NoteQuery {
        folder: Some("a_b".into()),
        ..NoteQuery::default()
    };
    assert_eq!(svc.list_notes(&a, &q).unwrap().len(), 1);
}

#[test]
fn scopes_and_owner_isolation() {
    let (svc, a) = setup();
    let n = svc.create_note(&a, note("Privat", None)).unwrap();

    let reader = Actor {
        scopes: vec![Scope::NotesRead],
        ..a.clone()
    };
    assert!(svc.get_note(&reader, n.id).is_ok());
    assert!(matches!(
        svc.create_note(&reader, note("x", None)),
        Err(Error::Forbidden(Scope::NotesWrite))
    ));
    assert!(matches!(
        svc.list_audit(&reader, None, None),
        Err(Error::Forbidden(Scope::Admin))
    ));

    let stranger = Actor {
        owner_id: svc.ensure_owner("other@example.com").unwrap(),
        ..a.clone()
    };
    assert!(matches!(
        svc.get_note(&stranger, n.id),
        Err(Error::NotFound)
    ));
    assert!(
        svc.list_notes(&stranger, &NoteQuery::default())
            .unwrap()
            .is_empty()
    );
    // Fremde ID wiederverwenden: Konflikt, kein Zugriff.
    let mut steal = note("x", None);
    steal.id = Some(n.id);
    assert!(matches!(
        svc.create_note(&stranger, steal),
        Err(Error::Conflict { .. })
    ));
}

#[test]
fn knowledge_lifecycle() {
    let (svc, a) = setup();
    let agent = Actor {
        source: Source::Agent,
        scopes: vec![Scope::KnowledgeRead, Scope::KnowledgeWrite],
        ..a.clone()
    };
    let k = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: " Jakob mag Rust. ".into(),
                kind: KnowledgeKind::Preference,
                scope: Some("tech".into()),
                confidence: Some(0.9),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    assert_eq!(k.content, "Jakob mag Rust.");

    // Dubletten-Schutz ohne Modell: gleicher Text (Groß-/Kleinschreibung, Satzzeichen egal).
    let again = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "jakob mag  Rust!".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    let dup = again.duplicate.expect("duplicate");
    assert_eq!((dup.reason.as_str(), dup.similarity), ("text", 1.0));
    assert_eq!(again.knowledge.id, k.id);
    let forced = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "jakob mag  Rust!".into(),
                allow_duplicate: true,
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(forced.duplicate.is_none());
    assert_ne!(forced.knowledge.id, k.id);
    svc.forget_knowledge(&agent, forced.knowledge.id, None)
        .unwrap();
    assert_eq!(
        svc.list_knowledge(&agent, &KnowledgeQuery::default())
            .unwrap()
            .len(),
        1
    );

    assert!(matches!(
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: "x".into(),
                confidence: Some(2.0),
                ..NewKnowledge::default()
            }
        ),
        Err(Error::Validation(_))
    ));

    let patch: KnowledgePatch = serde_json::from_str(r#"{"version":1,"scope":null}"#).unwrap();
    let k = svc.update_knowledge(&agent, k.id, patch).unwrap();
    assert_eq!((k.version, k.scope.as_deref()), (2, None));

    let q = KnowledgeQuery {
        kind: Some(KnowledgeKind::Preference),
        ..KnowledgeQuery::default()
    };
    assert_eq!(svc.list_knowledge(&agent, &q).unwrap().len(), 1);

    let k = svc.forget_knowledge(&agent, k.id, Some(2)).unwrap();
    assert!(k.deleted_at.is_some());
    assert!(
        svc.list_knowledge(&agent, &KnowledgeQuery::default())
            .unwrap()
            .is_empty()
    );
    let k = svc.restore_knowledge(&agent, k.id, 1, None).unwrap();
    assert_eq!(
        (k.version, k.scope.as_deref(), k.deleted_at),
        (4, Some("tech"), None)
    );
    assert_eq!(svc.knowledge_revisions(&agent, k.id).unwrap().len(), 4);

    // Notiz-Scopes reichen nicht für Wissen.
    let notes_only = Actor {
        scopes: vec![Scope::NotesRead],
        ..a
    };
    assert!(matches!(
        svc.get_knowledge(&notes_only, k.id),
        Err(Error::Forbidden(_))
    ));
}

#[test]
fn api_tokens() {
    use blossom_service::ClientKind;
    let (svc, a) = setup();
    let (client, token) = svc
        .create_api_token(
            a.owner_id,
            "Claude Code",
            ClientKind::Agent,
            &[Scope::NotesRead],
        )
        .unwrap();
    let actor = svc.authenticate(&token).unwrap();
    assert_eq!(actor.owner_id, a.owner_id);
    assert_eq!(actor.client_id, Some(client.id));
    assert_eq!(actor.source, Source::Agent);
    assert!(actor.has(Scope::NotesRead) && !actor.has(Scope::NotesWrite));

    // Schreibzugriffe des Agenten landen mit Client-ID im Audit.
    assert!(matches!(
        svc.authenticate("bls_nope"),
        Err(Error::Unauthorized)
    ));
    assert!(matches!(
        svc.authenticate("garbage"),
        Err(Error::Unauthorized)
    ));

    let clients = svc.list_clients(&a).unwrap();
    assert_eq!(clients.len(), 1);
    assert!(clients[0].last_seen.is_some());
    assert_eq!(svc.revoke_client(&a, client.id).unwrap(), 1);
    assert!(matches!(svc.authenticate(&token), Err(Error::Unauthorized)));
}

#[test]
fn google_sessions() {
    use blossom_service::GoogleIdentity;
    let (svc, a) = setup();
    let allowed = vec!["jakob@example.com".to_owned()];
    let id = GoogleIdentity {
        sub: "g-123".into(),
        email: "Jakob@example.com".into(),
        email_verified: true,
        name: Some("Jakob".into()),
    };
    let s = svc.login_google(&id, &allowed).unwrap();
    let auth = svc.authenticate_session(&s.token).unwrap();
    assert_eq!(
        auth.actor.owner_id, a.owner_id,
        "matched by email to the owner"
    );
    assert!(auth.actor.has(Scope::Admin));
    let info = svc.session_info(&s.token).unwrap();
    assert_eq!(info.name.as_deref(), Some("Jakob"));
    assert_eq!(info.csrf_token, auth.csrf);

    // Gleicher Web-Client bei weiteren Sessions.
    let s2 = svc.login_google(&id, &allowed).unwrap();
    assert_eq!(
        svc.authenticate_session(&s2.token).unwrap().actor.client_id,
        auth.actor.client_id
    );

    // Nicht zugelassen oder unbestätigt.
    let other = GoogleIdentity {
        email: "x@example.com".into(),
        sub: "g-9".into(),
        ..id.clone()
    };
    assert!(matches!(
        svc.login_google(&other, &allowed),
        Err(Error::AccountNotAllowed)
    ));
    let unverified = GoogleIdentity {
        email_verified: false,
        ..id.clone()
    };
    assert!(svc.login_google(&unverified, &allowed).is_err());

    svc.logout(&s.token).unwrap();
    assert!(matches!(
        svc.authenticate_session(&s.token),
        Err(Error::Unauthorized)
    ));
    assert!(svc.authenticate_session(&s2.token).is_ok());
}

#[test]
fn api_token_web_login_only_for_web_tokens() {
    use blossom_service::ClientKind;
    let (svc, a) = setup();
    let (_, web) = svc
        .create_api_token(a.owner_id, "local", ClientKind::Web, &[Scope::Admin])
        .unwrap();
    let (session, info) = svc.login_api_token(&web).unwrap();
    assert!(svc.authenticate_session(&session.token).is_ok());
    assert!(!info.csrf_token.is_empty());

    // Agent-/Android-Tokens dürfen keine Web-Session erzeugen.
    for kind in [ClientKind::Agent, ClientKind::Android] {
        let (_, t) = svc
            .create_api_token(a.owner_id, "x", kind, &[Scope::Admin])
            .unwrap();
        assert!(matches!(svc.login_api_token(&t), Err(Error::Unauthorized)));
    }
    assert!(matches!(
        svc.login_api_token("bls_nope"),
        Err(Error::Unauthorized)
    ));
}

#[test]
fn folder_move_delete_and_rename() {
    let (svc, a) = setup();
    let n1 = svc
        .create_note(&a, note("a", Some("Projekte/Blossom/")))
        .unwrap();
    svc.create_note(&a, note("b", Some("Projekte/"))).unwrap();
    svc.create_note(&a, note("a", Some("Archiv/"))).unwrap();
    svc.create_folder(&a, "Projekte/Leer").unwrap();

    // Umbenennen inkl. Unterordner und leerem Ordner
    let r = svc.move_folder(&a, "Projekte", "Work").unwrap();
    assert_eq!(r.notes, 2);
    let paths: Vec<_> = svc
        .folder_tree(&a)
        .unwrap()
        .iter()
        .map(|f| f.path.to_string())
        .collect();
    assert_eq!(paths, ["Archiv", "Work", "Work/Blossom", "Work/Leer"]);
    assert_eq!(
        svc.get_note(&a, n1.id).unwrap().path.as_str(),
        "Work/Blossom/a.md"
    );
    assert!(svc.note_revisions(&a, n1.id).unwrap().len() >= 2);

    // Zusammenführen mit Kollision → Suffix
    svc.move_folder(&a, "Work/Blossom", "Archiv").unwrap();
    assert_eq!(
        svc.get_note(&a, n1.id).unwrap().path.as_str(),
        "Archiv/a (2).md"
    );

    // Ziel im eigenen Unterbaum und unbekannte Quelle
    assert!(svc.move_folder(&a, "Work", "Work/x").is_err());
    assert!(matches!(
        svc.move_folder(&a, "Nix", "Y"),
        Err(Error::NotFound)
    ));

    // Bulk-Move, Umbenennen mit Slug
    let moved = svc.move_notes(&a, &[n1.id], "Work").unwrap();
    assert_eq!(moved[0].path.as_str(), "Work/a (2).md");
    let r = svc.rename_note(&a, n1.id, "Neuer Titel", None).unwrap();
    assert_eq!(r.path.as_str(), "Work/Neuer Titel.md");
    assert_eq!(r.title, "Neuer Titel");

    // Rekursives Löschen → Papierkorb
    let d = svc.delete_folder_tree(&a, "Work").unwrap();
    assert_eq!(d.notes, 2);
    assert!(
        svc.folder_tree(&a)
            .unwrap()
            .iter()
            .all(|f| f.path.as_str() != "Work")
    );
    assert!(svc.get_note(&a, n1.id).unwrap().deleted_at.is_some());
}
