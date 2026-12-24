//! Mandantentrennung (ADR 0021): Daten eines Workspaces sind für andere unsichtbar.

use blossom_service::{
    Error, KnowledgeQuery, NoteQuery, SearchQuery, Service, Store,
    domain::{Actor, KnowledgeKind, NewKnowledge, NewNote, Scope, Source, WorkspaceRole},
};

fn actor_for(svc: &Service, email: &str) -> Actor {
    Actor {
        owner_id: svc.ensure_owner(email).unwrap(),
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    }
}

#[test]
fn every_user_gets_a_personal_workspace() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor_for(&svc, "a@example.com");
    let list = svc.list_workspaces(&a).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, a.owner_id);
    assert_eq!(list[0].kind, "personal");
    assert_eq!(list[0].role, WorkspaceRole::Owner);
    let ctx = svc.workspace_ctx(&a, None).unwrap();
    assert_eq!(ctx.workspace_id, a.workspace_id());
    assert!(ctx.role.can_write());
}

#[test]
fn foreign_workspace_is_not_found() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor_for(&svc, "a@example.com");
    let b = actor_for(&svc, "b@example.com");
    let err = svc.workspace_ctx(&a, Some(b.workspace_id())).unwrap_err();
    assert!(matches!(err, Error::NotFound));
    let err = svc
        .workspace_ctx(&a, Some(blossom_service::domain::Id::new()))
        .unwrap_err();
    assert!(matches!(err, Error::NotFound));
}

#[test]
fn content_does_not_leak_between_workspaces() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor_for(&svc, "a@example.com");
    let b = actor_for(&svc, "b@example.com");

    let note = svc
        .create_note(
            &a,
            NewNote {
                title: "Geheimplan Zeppelin".into(),
                body_md: "Zeppelin Zeppelin Zeppelin".into(),
                ..NewNote::default()
            },
        )
        .unwrap();
    svc.add_knowledge(
        &a,
        NewKnowledge {
            kind: KnowledgeKind::Fact,
            content: "Zeppelin fliegt nur bei A".into(),
            ..NewKnowledge::default()
        },
    )
    .unwrap();

    // B sieht nichts: weder per ID, Liste noch Suche.
    assert!(matches!(svc.get_note(&b, note.id), Err(Error::NotFound)));
    assert!(
        svc.list_notes(&b, &NoteQuery::default())
            .unwrap()
            .is_empty()
    );
    assert!(
        svc.list_knowledge(&b, &KnowledgeQuery::default())
            .unwrap()
            .is_empty()
    );
    let hits = svc
        .search(
            &b,
            &SearchQuery {
                query: "Zeppelin".into(),
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert!(hits.is_empty());

    // A sieht es weiterhin.
    assert_eq!(svc.list_notes(&a, &NoteQuery::default()).unwrap().len(), 1);
    let hits = svc
        .search(
            &a,
            &SearchQuery {
                query: "Zeppelin".into(),
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert!(!hits.is_empty());
}

fn plain_user(svc: &Service, email: &str) -> Actor {
    // Google-Login legt Konten mit Rolle `user` an (kein Instanz-Admin).
    svc.login_google(
        &blossom_service::GoogleIdentity {
            sub: format!("sub-{email}"),
            email: email.into(),
            email_verified: true,
            name: None,
        },
        &[email.to_string()],
    )
    .unwrap();
    actor_for(svc, email)
}

fn note(title: &str) -> NewNote {
    NewNote {
        title: title.into(),
        body_md: title.into(),
        ..NewNote::default()
    }
}

#[test]
fn teams_roles_and_isolation() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let admin = actor_for(&svc, "admin@example.com");
    let bob = plain_user(&svc, "bob@example.com");
    let eve = plain_user(&svc, "eve@example.com");

    // Nur Instanz-Admins legen Teams an.
    assert!(matches!(
        svc.create_team(&bob, "Bobs Team"),
        Err(Error::Forbidden(_))
    ));
    let team = svc.create_team(&admin, "Marketing Team").unwrap();
    assert_eq!(team.slug, "marketing-team");
    assert_eq!(
        svc.create_team(&admin, "Marketing Team").unwrap().slug,
        "marketing-team-2"
    );
    assert_eq!(team.role, WorkspaceRole::Owner);

    // Mitglieder: bob schreibt, eve liest nur, andere sehen das Team nicht.
    svc.set_member(&admin, team.id, "bob@example.com", WorkspaceRole::Member)
        .unwrap();
    svc.set_member(&admin, team.id, "eve@example.com", WorkspaceRole::Guest)
        .unwrap();
    assert!(matches!(
        svc.set_member(&bob, team.id, "eve@example.com", WorkspaceRole::Member),
        Err(Error::Forbidden(_))
    ));

    let in_team = |a: &Actor| svc.scoped_actor(a, Some(&team.id.to_string())).unwrap();
    let (admin_t, bob_t, eve_t) = (in_team(&admin), in_team(&bob), in_team(&eve));
    let team_note = svc.create_note(&bob_t, note("Kampagne")).unwrap();
    assert!(matches!(
        svc.create_note(&eve_t, note("Gast schreibt")),
        Err(Error::Forbidden(_))
    ));
    // Gast liest, Slug funktioniert wie ID.
    assert_eq!(
        svc.get_note(&eve_t, team_note.id).unwrap().title,
        "Kampagne"
    );
    let by_slug = svc.scoped_actor(&bob, Some("marketing-team")).unwrap();
    assert_eq!(by_slug.owner_id, team.id);
    assert!(
        svc.list_notes(&admin_t, &NoteQuery::default())
            .unwrap()
            .len()
            == 1
    );

    // Persönliche Workspaces und Team bleiben getrennt.
    assert!(
        svc.list_notes(&bob, &NoteQuery::default())
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        svc.get_note(&bob, team_note.id),
        Err(Error::NotFound)
    ));
    svc.create_note(&bob, note("Privat")).unwrap();
    assert_eq!(
        svc.list_notes(&bob_t, &NoteQuery::default()).unwrap().len(),
        1
    );
    assert!(
        svc.list_notes(&admin, &NoteQuery::default())
            .unwrap()
            .is_empty()
    );

    // Wer nicht Mitglied ist, bekommt NotFound.
    let outsider = plain_user(&svc, "mallory@example.com");
    assert!(matches!(
        svc.scoped_actor(&outsider, Some("marketing-team")),
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.list_members(&outsider, team.id),
        Err(Error::NotFound)
    ));

    // Mitglied entfernen: danach kein Zugriff mehr.
    svc.remove_member(&admin, team.id, bob.owner_id).unwrap();
    assert!(matches!(
        svc.scoped_actor(&bob, Some("marketing-team")),
        Err(Error::NotFound)
    ));
    // Der letzte Owner bleibt.
    assert!(matches!(
        svc.remove_member(&admin, team.id, admin.owner_id),
        Err(Error::Conflict { .. })
    ));
    assert!(matches!(
        svc.set_member(&admin, team.id, "admin@example.com", WorkspaceRole::Member),
        Err(Error::Conflict { .. })
    ));
    // Persönliche Workspaces haben keine Mitglieder.
    assert!(matches!(
        svc.set_member(
            &admin,
            admin.owner_id,
            "bob@example.com",
            WorkspaceRole::Member
        ),
        Err(Error::Conflict { .. })
    ));
}

#[test]
fn agents_need_a_grant_per_team_and_obey_the_write_policy() {
    use blossom_service::ClientKind;
    let svc = Service::new(Store::open_in_memory().unwrap());
    let admin = actor_for(&svc, "admin@example.com");
    let other = actor_for(&svc, "other@example.com");
    let team = svc.create_team(&admin, "Labor").unwrap();
    let foreign = svc.create_team(&other, "Fremd").unwrap();

    let (client, token) = svc
        .create_api_token(
            admin.owner_id,
            "claude",
            ClientKind::Agent,
            &[
                Scope::NotesRead,
                Scope::NotesWrite,
                Scope::KnowledgeRead,
                Scope::KnowledgeWrite,
            ],
        )
        .unwrap();
    let agent = svc.authenticate(&token).unwrap();
    assert_eq!(agent.source, Source::Agent);

    // Ohne Freigabe gibt es das Team für den Agenten nicht.
    assert!(matches!(
        svc.scoped_actor(&agent, Some("labor")),
        Err(Error::NotFound)
    ));
    assert_eq!(svc.list_workspaces(&agent).unwrap().len(), 1);
    // Der Nutzer selbst kommt hinein.
    assert!(svc.scoped_actor(&admin, Some("labor")).is_ok());

    // Agenten dürfen keine Freigaben setzen, Fremde Teams lassen sich nicht freigeben.
    assert!(matches!(
        svc.set_client_workspaces(&agent, client.id, &[team.id]),
        Err(Error::UserOnly)
    ));
    assert!(matches!(
        svc.set_client_workspaces(&admin, client.id, &[foreign.id]),
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.set_client_workspaces(&admin, client.id, &[admin.owner_id]),
        Err(Error::NotFound)
    ));

    svc.set_client_workspaces(&admin, client.id, &[team.id, team.id])
        .unwrap();
    assert_eq!(
        svc.client_workspaces(&admin, client.id).unwrap(),
        vec![team.id]
    );
    let in_team = svc.scoped_actor(&agent, Some("labor")).unwrap();
    assert_eq!(in_team.owner_id, team.id);
    svc.create_note(&in_team, note("Vom Agenten")).unwrap();
    assert_eq!(svc.list_workspaces(&agent).unwrap().len(), 2);

    // Team verbietet Agenten das Schreiben: lesen geht, schreiben nicht. Nutzer bleiben frei.
    svc.set_agent_write(&admin, team.id, "off").unwrap();
    let ro = svc.scoped_actor(&agent, Some("labor")).unwrap();
    assert_eq!(svc.list_notes(&ro, &NoteQuery::default()).unwrap().len(), 1);
    assert!(matches!(
        svc.create_note(&ro, note("Verboten")),
        Err(Error::Forbidden(_))
    ));
    let user_in_team = svc.scoped_actor(&admin, Some("labor")).unwrap();
    svc.create_note(&user_in_team, note("Vom Nutzer")).unwrap();
    assert!(matches!(
        svc.set_agent_write(&agent, team.id, "on"),
        Err(Error::UserOnly)
    ));
    assert!(svc.set_agent_write(&admin, team.id, "vielleicht").is_err());

    // Widerruf der Freigabe schließt den Agenten sofort wieder aus.
    svc.set_client_workspaces(&admin, client.id, &[]).unwrap();
    assert!(matches!(
        svc.scoped_actor(&agent, Some("labor")),
        Err(Error::NotFound)
    ));
}

#[test]
fn sharing_copies_or_moves_between_workspaces_with_provenance() {
    use blossom_service::{ShareKind, ShareMode};
    let svc = Service::new(Store::open_in_memory().unwrap());
    let admin = actor_for(&svc, "admin@example.com");
    let bob = plain_user(&svc, "bob@example.com");
    let team = svc.create_team(&admin, "Planung").unwrap();
    svc.set_member(&admin, team.id, "bob@example.com", WorkspaceRole::Guest)
        .unwrap();

    let draft = svc
        .create_note(
            &admin,
            NewNote {
                title: "Entwurf".into(),
                path: Some("Projekte/".into()),
                body_md: "Erst privat".into(),
                tags: vec!["plan".into()],
                ..NewNote::default()
            },
        )
        .unwrap();
    let fact = svc
        .add_knowledge(
            &admin,
            NewKnowledge {
                content: "Budget liegt bei 5000".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // Kopie ins Team: Original bleibt, Kopie ist im Team lesbar und unabhängig.
    let shared = svc
        .share_entry(
            &admin,
            &admin.owner_id.to_string(),
            "planung",
            ShareKind::Note,
            draft.id,
            ShareMode::Copy,
        )
        .unwrap();
    assert_eq!(shared.workspace_id, team.id);
    let team_actor = svc.scoped_actor(&admin, Some("planung")).unwrap();
    let copy = svc.get_note(&team_actor, shared.id).unwrap();
    assert_eq!(
        (copy.title.as_str(), copy.body_md.as_str()),
        ("Entwurf", "Erst privat")
    );
    assert!(copy.path.as_str().starts_with("Projekte/"));
    assert_eq!(copy.tags, ["plan"]);
    assert!(svc.get_note(&admin, draft.id).unwrap().deleted_at.is_none());

    // Verschieben: Original landet im Papierkorb des Quell-Workspaces.
    svc.share_entry(
        &admin,
        "planung",
        "planung",
        ShareKind::Note,
        copy.id,
        ShareMode::Copy,
    )
    .expect_err("same workspace");
    let moved = svc
        .share_entry(
            &admin,
            &admin.owner_id.to_string(),
            "planung",
            ShareKind::Knowledge,
            fact.id,
            ShareMode::Move,
        )
        .unwrap();
    assert!(
        svc.get_knowledge(&admin, fact.id)
            .unwrap()
            .knowledge
            .deleted_at
            .is_some()
    );
    assert_eq!(
        svc.get_knowledge(&team_actor, moved.id)
            .unwrap()
            .knowledge
            .content,
        "Budget liegt bei 5000"
    );

    // Gäste dürfen nichts ins Team teilen, Fremde kennen das Team nicht, Agenten teilen nie.
    let bob_note = svc.create_note(&bob, note("Bobs Idee")).unwrap();
    assert!(matches!(
        svc.share_entry(
            &bob,
            &bob.owner_id.to_string(),
            "planung",
            ShareKind::Note,
            bob_note.id,
            ShareMode::Copy
        ),
        Err(Error::Forbidden(_))
    ));
    let outsider = plain_user(&svc, "mallory@example.com");
    assert!(matches!(
        svc.share_entry(
            &outsider,
            &outsider.owner_id.to_string(),
            "planung",
            ShareKind::Note,
            bob_note.id,
            ShareMode::Copy
        ),
        Err(Error::NotFound)
    ));
    // Fremde Einträge lassen sich nicht über einen anderen Quell-Workspace holen.
    assert!(matches!(
        svc.share_entry(
            &admin,
            &admin.owner_id.to_string(),
            "planung",
            ShareKind::Note,
            bob_note.id,
            ShareMode::Copy
        ),
        Err(Error::NotFound)
    ));
}

#[test]
fn agents_cannot_manage_teams_even_with_admin_scope_and_grant() {
    use blossom_service::ClientKind;
    let svc = Service::new(Store::open_in_memory().unwrap());
    let admin = actor_for(&svc, "admin@example.com");
    let team = svc.create_team(&admin, "Labor").unwrap();
    let (client, token) = svc
        .create_api_token(
            admin.owner_id,
            "claude",
            ClientKind::Agent,
            &[Scope::NotesRead, Scope::NotesWrite, Scope::Admin],
        )
        .unwrap();
    let agent = svc.authenticate(&token).unwrap();
    svc.set_client_workspaces(&admin, client.id, &[team.id])
        .unwrap();

    let user_only = |r: Result<(), Error>| assert!(matches!(r, Err(Error::UserOnly)), "{r:?}");
    user_only(svc.create_team(&agent, "X").map(|_| ()));
    user_only(svc.list_members(&agent, team.id).map(|_| ()));
    user_only(svc.set_member(&agent, team.id, "evil@example.com", WorkspaceRole::Admin));
    user_only(svc.remove_member(&agent, team.id, admin.owner_id));
    user_only(
        svc.create_invite(&agent, team.id, WorkspaceRole::Member, None, None, false)
            .map(|_| ()),
    );
    user_only(svc.list_invites(&agent, team.id).map(|_| ()));
    user_only(svc.accept_invite(&agent, "token").map(|_| ()));

    // Übertragen (Teilen) bleibt Nutzern vorbehalten, auch mit Freigabe.
    let n = svc.create_note(&admin, note("Privat")).unwrap();
    assert!(matches!(
        svc.share_entry(
            &agent,
            &admin.owner_id.to_string(),
            "labor",
            blossom_service::ShareKind::Note,
            n.id,
            blossom_service::ShareMode::Copy,
        ),
        Err(Error::UserOnly)
    ));

    // Im freigegebenen Team behält der Agent kein Admin.
    let scoped = svc.scoped_actor(&agent, Some("labor")).unwrap();
    assert!(!scoped.has(Scope::Admin));
    assert!(scoped.has(Scope::NotesWrite));

    // Mit dem Widerruf verfallen die Freigaben.
    svc.revoke_client(&admin, client.id).unwrap();
    assert!(svc.client_workspaces(&admin, client.id).unwrap().is_empty());
}

#[test]
fn proposals_can_be_rejected_and_are_limited_per_user() {
    use blossom_service::{ClientKind, ShareKind, ShareMode};
    let svc = Service::new(Store::open_in_memory().unwrap());
    let admin = actor_for(&svc, "admin@example.com");
    let team = svc.create_team(&admin, "Labor").unwrap();
    let (client, token) = svc
        .create_api_token(
            admin.owner_id,
            "claude",
            ClientKind::Agent,
            &[Scope::NotesRead, Scope::NotesWrite],
        )
        .unwrap();
    let agent = svc.authenticate(&token).unwrap();
    svc.set_client_workspaces(&admin, client.id, &[team.id])
        .unwrap();
    let n = svc.create_note(&admin, note("Privat")).unwrap();

    let p = svc
        .propose_share(
            &agent,
            None,
            "labor",
            ShareKind::Note,
            n.id,
            ShareMode::Move,
        )
        .unwrap();
    assert_eq!(p.agent, "claude");
    // Gleiche Quelle und Ziel, fremde Einträge und ungültige Workspaces scheitern.
    assert!(
        svc.propose_share(
            &agent,
            Some("labor"),
            "labor",
            ShareKind::Note,
            n.id,
            ShareMode::Copy
        )
        .is_err()
    );
    assert!(
        svc.propose_share(
            &agent,
            None,
            "unbekannt",
            ShareKind::Note,
            n.id,
            ShareMode::Copy
        )
        .is_err()
    );

    svc.decide_share_proposal(&admin, p.id, false).unwrap();
    assert!(svc.list_share_proposals(&admin).unwrap().is_empty());
    // Nach der Ablehnung liegt nichts im Team und das Original ist unberührt.
    let scoped = svc.scoped_actor(&admin, Some("labor")).unwrap();
    assert!(svc.get_note(&scoped, n.id).is_err());
    assert!(svc.get_note(&admin, n.id).unwrap().deleted_at.is_none());

    for i in 0..50 {
        let m = svc
            .create_note(&admin, note(&format!("Privat {i}")))
            .unwrap();
        svc.propose_share(
            &agent,
            None,
            "labor",
            ShareKind::Note,
            m.id,
            ShareMode::Copy,
        )
        .unwrap();
    }
    let extra = svc.create_note(&admin, note("Zu viel")).unwrap();
    assert!(
        svc.propose_share(
            &agent,
            None,
            "labor",
            ShareKind::Note,
            extra.id,
            ShareMode::Copy
        )
        .is_err()
    );
}

#[test]
fn proposals_are_exact_single_use_and_need_write_rights() {
    use blossom_service::{ClientKind, ShareKind, ShareMode};
    let svc = Service::new(Store::open_in_memory().unwrap());
    let admin = actor_for(&svc, "admin@example.com");
    let team = svc.create_team(&admin, "Labor").unwrap();
    let mk = |name: &str, scopes: &[Scope]| {
        let (c, t) = svc
            .create_api_token(admin.owner_id, name, ClientKind::Agent, scopes)
            .unwrap();
        svc.set_client_workspaces(&admin, c.id, &[team.id]).unwrap();
        svc.authenticate(&t).unwrap()
    };
    let agent = mk("schreiber", &[Scope::NotesRead, Scope::NotesWrite]);
    let reader = mk("leser", &[Scope::NotesRead]);
    let n = svc.create_note(&admin, note("Privat")).unwrap();

    // Nur Lesen reicht nicht für einen Vorschlag.
    assert!(
        svc.propose_share(
            &reader,
            None,
            "labor",
            ShareKind::Note,
            n.id,
            ShareMode::Copy
        )
        .is_err()
    );
    let p = svc
        .propose_share(
            &agent,
            None,
            "labor",
            ShareKind::Note,
            n.id,
            ShareMode::Copy,
        )
        .unwrap();
    // Ein offener Vorschlag je Eintrag und Ziel.
    assert!(
        svc.propose_share(
            &agent,
            None,
            "labor",
            ShareKind::Note,
            n.id,
            ShareMode::Move
        )
        .is_err()
    );

    // Der Eintrag ändert sich nach dem Vorschlag: Übernehmen scheitert, der Vorschlag bleibt offen.
    svc.update_note(
        &admin,
        n.id,
        blossom_service::domain::NotePatch {
            body_md: Some("Etwas ganz anderes".into()),
            version: Some(n.version),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(matches!(
        svc.decide_share_proposal(&admin, p.id, true),
        Err(Error::Conflict { .. })
    ));
    assert_eq!(svc.list_share_proposals(&admin).unwrap().len(), 1);

    // Neuer Vorschlag zum aktuellen Stand: Übernehmen klappt genau einmal.
    svc.decide_share_proposal(&admin, p.id, false).unwrap();
    let p2 = svc
        .propose_share(
            &agent,
            None,
            "labor",
            ShareKind::Note,
            n.id,
            ShareMode::Copy,
        )
        .unwrap();
    assert!(p2.excerpt.contains("Etwas ganz anderes"));
    svc.decide_share_proposal(&admin, p2.id, true).unwrap();
    assert!(svc.decide_share_proposal(&admin, p2.id, true).is_err());
    let scoped = svc.scoped_actor(&admin, Some("labor")).unwrap();
    assert_eq!(
        svc.list_notes(&scoped, &NoteQuery::default())
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn team_entries_and_versions_name_the_other_member_but_not_yourself() {
    use blossom_service::ClientKind;
    let svc = Service::new(Store::open_in_memory().unwrap());
    let admin = actor_for(&svc, "jana@example.com");
    let bob = plain_user(&svc, "bob.meier@example.com");
    let team = svc.create_team(&admin, "Küche").unwrap();
    svc.set_member(
        &admin,
        team.id,
        "bob.meier@example.com",
        WorkspaceRole::Member,
    )
    .unwrap();

    // Eigene Clients, damit Einträge einem Nutzer zugeordnet sind.
    let with_client = |a: &Actor, name: &str| {
        let (client, _) = svc
            .create_api_token(a.owner_id, name, ClientKind::Web, &[Scope::Admin])
            .unwrap();
        Actor {
            client_id: Some(client.id),
            ..a.clone()
        }
    };
    let (admin_c, bob_c) = (with_client(&admin, "web"), with_client(&bob, "web"));
    let ws = team.id.to_string();
    let bob_t = svc.scoped_actor(&bob_c, Some(&ws)).unwrap();
    let admin_t = svc.scoped_actor(&admin_c, Some(&ws)).unwrap();
    let created = svc.create_note(&bob_t, note("Speiseplan")).unwrap();

    let author = |a: &Actor| {
        let page = svc
            .list_entries(a, &blossom_service::EntryQuery::default())
            .unwrap();
        let item = page.items.into_iter().find(|e| e.id == created.id).unwrap();
        (item.author.kind, item.author.name)
    };
    assert_eq!(author(&admin_t), ("user".into(), Some("bob.meier".into())));
    assert_eq!(author(&bob_t), ("user".into(), None));

    let version_author = |a: &Actor| {
        let revisions = svc.note_revisions(a, created.id).unwrap();
        let author = revisions[0].author.clone().unwrap();
        (author.kind, author.name)
    };
    assert_eq!(
        version_author(&admin_t),
        ("user".into(), Some("bob.meier".into()))
    );
    assert_eq!(version_author(&bob_t), ("user".into(), None));
}
