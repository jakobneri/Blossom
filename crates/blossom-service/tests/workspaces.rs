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
