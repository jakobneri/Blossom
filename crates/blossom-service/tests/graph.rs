use blossom_service::{
    Error, SearchQuery, SearchScope, Service, Store,
    domain::{
        Actor, EntityRef, KnowledgePatch, NewKnowledge, NewNote, NodeKind, NotePatch, Scope, Source,
    },
};

fn setup() -> (Service, Actor) {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let owner = svc.ensure_owner("jakob@example.com").unwrap();
    let actor = Actor {
        owner_id: owner,
        client_id: None,
        source: Source::Agent,
        scopes: vec![
            Scope::NotesRead,
            Scope::NotesWrite,
            Scope::KnowledgeRead,
            Scope::KnowledgeWrite,
        ],
        rights: Default::default(),
    };
    (svc, actor)
}

fn q(query: &str) -> SearchQuery {
    SearchQuery {
        query: query.into(),
        ..SearchQuery::default()
    }
}

fn ent(name: &str) -> EntityRef {
    EntityRef {
        name: name.into(),
        entity_type: Some("project".into()),
    }
}

#[test]
fn search_finds_notes_and_knowledge() {
    let (svc, a) = setup();
    let n = svc
        .create_note(
            &a,
            NewNote {
                path: Some("Projekte/".into()),
                title: "Gartenplan".into(),
                body_md: "Tomaten neben Basilikum pflanzen.\n\nKartoffeln im Mai.".into(),
                tags: vec!["garten".into()],
                ..NewNote::default()
            },
        )
        .unwrap();
    let k = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Jakob mag keine Tomaten roh.".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    let hits = svc.search(&a, &q("tomaten")).unwrap();
    assert_eq!(hits.len(), 2);
    // Umlaute/Groß-klein egal, letzter Begriff als Präfix.
    let hits = svc.search(&a, &q("Basil")).unwrap();
    assert_eq!(hits[0].id, n.id);
    assert!(hits[0].snippet.contains("**Basilikum**"));
    // Titel und Pfad sind indexiert.
    assert_eq!(svc.search(&a, &q("gartenplan")).unwrap()[0].id, n.id);
    // UND, sonst Fallback ODER.
    assert_eq!(svc.search(&a, &q("tomaten roh")).unwrap()[0].id, k.id);
    assert_eq!(svc.search(&a, &q("kartoffeln zzz")).unwrap()[0].id, n.id);
    // Filter
    let only_k = SearchQuery {
        scope: Some(SearchScope::Knowledge),
        ..q("tomaten")
    };
    assert_eq!(
        svc.search(&a, &only_k).unwrap()[0].kind,
        NodeKind::Knowledge
    );
    let in_folder = SearchQuery {
        path: Some("Inbox".into()),
        ..q("tomaten")
    };
    assert!(svc.search(&a, &in_folder).unwrap().is_empty());
    let tagged = SearchQuery {
        tags: vec!["garten".into()],
        ..q("tomaten")
    };
    assert_eq!(svc.search(&a, &tagged).unwrap().len(), 1);

    // Änderung und Löschen halten den Index aktuell.
    svc.update_note(
        &a,
        n.id,
        NotePatch {
            body_md: Some("Nur noch Zucchini.".into()),
            ..NotePatch::default()
        },
    )
    .unwrap();
    assert_eq!(svc.search(&a, &q("tomaten")).unwrap().len(), 1);
    assert_eq!(svc.search(&a, &q("zucchini")).unwrap().len(), 1);
    svc.forget_knowledge(&a, k.id, None).unwrap();
    assert!(svc.search(&a, &q("tomaten")).unwrap().is_empty());

    // Scope ohne Leserecht
    let reader = Actor {
        scopes: vec![Scope::KnowledgeRead],
        ..a.clone()
    };
    assert!(svc.search(&reader, &q("zucchini")).unwrap().is_empty());
    let none = Actor {
        scopes: vec![],
        ..a.clone()
    };
    assert!(matches!(
        svc.search(&none, &q("x")),
        Err(Error::Forbidden(_))
    ));
    assert!(matches!(
        svc.search(&a, &q(" \" ")),
        Err(Error::Validation(_))
    ));
}

#[test]
fn entities_and_links() {
    let (svc, a) = setup();
    let n = svc
        .create_note(
            &a,
            NewNote {
                title: "Pi Setup".into(),
                entities: vec![ent("Blossom"), ent("  raspberry   pi ")],
                ..NewNote::default()
            },
        )
        .unwrap();
    let k = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Blossom läuft auf Port 8161.".into(),
                entities: vec![EntityRef {
                    name: "blossom".into(),
                    entity_type: None,
                }],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    let d = svc.get_entity(&a, "BLOSSOM").unwrap();
    assert_eq!(d.entity.name, "Blossom");
    assert_eq!(d.entity.entity_type, "project");
    assert_eq!(d.notes.len(), 1);
    assert_eq!(d.knowledge[0].id, k.id);

    let e = svc.link(&a, "Jakob", "Blossom", "Works On").unwrap();
    assert_eq!(e.relation, "works_on");
    // Doppelt setzen ist idempotent.
    svc.link(&a, "jakob", "blossom", "works_on").unwrap();
    let d = svc.get_entity(&a, &d.entity.id.to_string()).unwrap();
    assert_eq!(d.relations.len(), 1);
    assert_eq!(d.relations[0].direction, "in");
    assert_eq!(d.relations[0].node.label, "Jakob");
    let jakob = svc.get_entity(&a, "jakob").unwrap();
    assert_eq!(jakob.entity.entity_type, "concept");
    assert_eq!(jakob.relations[0].direction, "out");

    // Notiz-Link per Pfad, Entitäten ersetzen.
    let n2 = svc
        .create_note(
            &a,
            NewNote {
                title: "Deploy".into(),
                links: vec![n.path.as_str().into()],
                ..NewNote::default()
            },
        )
        .unwrap();
    assert!(svc.link(&a, &n2.id.to_string(), "Blossom", "about").is_ok());
    svc.update_note(
        &a,
        n.id,
        NotePatch {
            entities: Some(vec![ent("Raspberry Pi")]),
            ..NotePatch::default()
        },
    )
    .unwrap();
    assert!(svc.get_entity(&a, "blossom").unwrap().notes.is_empty());
    assert_eq!(svc.get_entity(&a, "raspberry pi").unwrap().notes.len(), 1);
    svc.update_knowledge(
        &a,
        k.id,
        KnowledgePatch {
            entities: Some(vec![]),
            ..KnowledgePatch::default()
        },
    )
    .unwrap();
    assert!(svc.get_entity(&a, "blossom").unwrap().knowledge.is_empty());

    assert!(matches!(
        svc.get_entity(&a, "unbekannt"),
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.link(&a, "x", "y", "similar"),
        Err(Error::Validation(_))
    ));
    let bad_link = NewNote {
        title: "x".into(),
        links: vec!["Nope/Missing.md".into()],
        ..NewNote::default()
    };
    assert!(matches!(
        svc.create_note(&a, bad_link),
        Err(Error::Validation(_))
    ));
    // Nur lesen darf keine Entitäten anlegen.
    let reader = Actor {
        scopes: vec![Scope::KnowledgeRead, Scope::NotesRead],
        ..a.clone()
    };
    assert!(matches!(
        svc.link(&reader, "a", "b", "rel"),
        Err(Error::Forbidden(_))
    ));
}

#[test]
fn backfill_indexes_missing() {
    let (svc, a) = setup();
    assert_eq!(svc.reindex_missing().unwrap(), 0);
    svc.create_note(
        &a,
        NewNote {
            title: "Alt".into(),
            ..NewNote::default()
        },
    )
    .unwrap();
    assert_eq!(svc.reindex_missing().unwrap(), 0);
}

#[test]
fn part_of_links_entities_without_cycles_and_replaces_parent() {
    let (svc, a) = setup();
    svc.link(&a, "Minecraft", "Gaming", "part_of").unwrap();
    // Zyklus und Selbstbezug abgelehnt.
    assert!(matches!(
        svc.link(&a, "Gaming", "Minecraft", "part_of"),
        Err(Error::Validation(_))
    ));
    // Nur Entitäten.
    let n = svc
        .create_note(
            &a,
            NewNote {
                title: "X".into(),
                ..NewNote::default()
            },
        )
        .unwrap();
    assert!(matches!(
        svc.link(&a, &n.id.to_string(), "Gaming", "part_of"),
        Err(Error::Validation(_))
    ));
    // Ein Elternteil: neuer ersetzt alten.
    svc.link(&a, "Minecraft", "Spiele", "part_of").unwrap();
    let d = svc.get_entity(&a, "Minecraft").unwrap();
    let parents = d
        .relations
        .iter()
        .filter(|n| n.relation == "part_of" && n.direction == "out")
        .count();
    assert_eq!(parents, 1);
}
