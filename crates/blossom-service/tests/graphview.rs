use std::time::Instant;

use blossom_service::{
    Error, GraphQuery, Service, Store,
    domain::{Actor, EntityRef, NewKnowledge, NewNote, NodeKind, Scope, Source},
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

fn ent(name: &str) -> EntityRef {
    EntityRef {
        name: name.into(),
        entity_type: None,
    }
}

fn note(svc: &Service, a: &Actor, path: &str, title: &str, tags: &[&str], ents: &[&str]) {
    svc.create_note(
        a,
        NewNote {
            path: Some(path.into()),
            title: title.into(),
            body_md: format!("{title} text"),
            tags: tags.iter().map(|t| (*t).into()).collect(),
            entities: ents.iter().map(|e| ent(e)).collect(),
            ..NewNote::default()
        },
    )
    .unwrap();
}

#[test]
fn graph_layers_and_filters() {
    let (svc, a) = setup();
    note(&svc, &a, "Garten/", "Beete", &["garten"], &["Tomate"]);
    note(&svc, &a, "Arbeit/", "Blossom", &["code"], &["Rust"]);
    svc.add_knowledge(
        &a,
        NewKnowledge {
            content: "Rust ist schnell".into(),
            entities: vec![ent("Rust")],
            ..NewKnowledge::default()
        },
    )
    .unwrap();

    let g = svc.graph(&a, &GraphQuery::default()).unwrap();
    let count = |k: NodeKind| g.nodes.iter().filter(|n| n.kind == k).count();
    assert_eq!(count(NodeKind::Note), 2);
    assert_eq!(count(NodeKind::Knowledge), 1);
    assert_eq!(count(NodeKind::Entity), 2);
    assert_eq!(count(NodeKind::Tag), 0);
    assert_eq!(g.edges.len(), 3);
    let rust = g.nodes.iter().find(|n| n.label == "Rust").unwrap();
    assert_eq!(rust.degree, 2);

    // Ordnerfilter: nur die Notiz und was daran hängt.
    let g = svc
        .graph(
            &a,
            &GraphQuery {
                path: Some("Garten/".into()),
                layers: Some("notes,entities,knowledge,tags".into()),
                ..GraphQuery::default()
            },
        )
        .unwrap();
    let labels: Vec<_> = g.nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(labels.len(), 3, "{labels:?}");
    assert!(labels.contains(&"Beete") && labels.contains(&"Tomate"));
    assert!(labels.contains(&"#garten"));

    // Tagfilter
    let g = svc
        .graph(
            &a,
            &GraphQuery {
                tags: Some("code".into()),
                ..GraphQuery::default()
            },
        )
        .unwrap();
    assert_eq!(g.nodes.len(), 2);

    // Limit
    let g = svc
        .graph(
            &a,
            &GraphQuery {
                limit: Some(1),
                ..GraphQuery::default()
            },
        )
        .unwrap();
    assert!(g.truncated);
    assert_eq!(g.nodes.len(), 1);

    let bad = GraphQuery {
        layers: Some("foo".into()),
        ..GraphQuery::default()
    };
    assert!(matches!(svc.graph(&a, &bad), Err(Error::Validation(_))));

    // Scopes: ohne knowledge:read kein Wissen.
    let notes_only = Actor {
        scopes: vec![Scope::NotesRead],
        ..a.clone()
    };
    let g = svc.graph(&notes_only, &GraphQuery::default()).unwrap();
    assert!(g.nodes.iter().all(|n| n.kind != NodeKind::Knowledge));
}

#[test]
fn neighbors_by_depth() {
    let (svc, a) = setup();
    note(&svc, &a, "", "A", &[], &["X"]);
    note(&svc, &a, "", "B", &[], &["X", "Y"]);
    note(&svc, &a, "", "C", &[], &["Y"]);
    let g = svc.graph(&a, &GraphQuery::default()).unwrap();
    let id = |l: &str| g.nodes.iter().find(|n| n.label == l).unwrap().id;

    let one = svc.neighbors(&a, NodeKind::Note, id("A"), 1).unwrap();
    assert_eq!(one.nodes.len(), 2);
    let two = svc.neighbors(&a, NodeKind::Note, id("A"), 2).unwrap();
    assert_eq!(two.nodes.len(), 3);
    // A-X-B-Y-C: Tiefe ist auf 3 begrenzt, C bleibt draußen.
    let max = svc.neighbors(&a, NodeKind::Note, id("A"), 9).unwrap();
    assert_eq!(max.nodes.len(), 4);
    assert_eq!(max.edges.len(), 3);
    assert!(matches!(
        svc.neighbors(&a, NodeKind::Entity, id("A"), 1),
        Err(Error::NotFound)
    ));
}

#[test]
fn suggest_and_merge_entities() {
    let (svc, a) = setup();
    note(&svc, &a, "", "A", &[], &["Raspberry Pi"]);
    note(&svc, &a, "", "B", &[], &["Raspbery Pi", "Kaffee"]);
    let s = svc.entity_suggestions(&a).unwrap();
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].reason, "name");
    let (from, into) = (s[0].b.id, s[0].a.id);

    let merged = svc.merge_entity(&a, from, into).unwrap();
    assert_eq!(merged.aliases.len(), 1);
    let g = svc.graph(&a, &GraphQuery::default()).unwrap();
    let ents: Vec<_> = g
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Entity)
        .collect();
    assert_eq!(ents.len(), 2);
    let pi = ents.iter().find(|n| n.id == into).unwrap();
    assert_eq!(pi.degree, 2);
    assert!(svc.entity_suggestions(&a).unwrap().is_empty());
    assert!(matches!(
        svc.merge_entity(&a, from, into),
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.merge_entity(&a, into, into),
        Err(Error::Validation(_))
    ));
    let ro = Actor {
        scopes: vec![Scope::KnowledgeRead],
        ..a.clone()
    };
    assert!(matches!(
        svc.merge_entity(&ro, into, from),
        Err(Error::Forbidden(_))
    ));
}

/// Spec-Ziel: `/graph` mit 5.000 Knoten < 200 ms.
#[test]
fn graph_5000_nodes_fast() {
    let (svc, a) = setup();
    for i in 0..2500 {
        note(
            &svc,
            &a,
            "Bulk/",
            &format!("Note {i}"),
            &[],
            &[&format!("E{}", i)],
        );
    }
    let t = Instant::now();
    let g = svc
        .graph(
            &a,
            &GraphQuery {
                limit: Some(5000),
                ..GraphQuery::default()
            },
        )
        .unwrap();
    let ms = t.elapsed().as_millis();
    assert_eq!(g.nodes.len(), 5000);
    assert_eq!(g.edges.len(), 2500);
    eprintln!("graph 5000 nodes: {ms} ms");
    if !cfg!(debug_assertions) {
        assert!(ms < 200, "{ms} ms");
    }
}

#[test]
fn wikilinks_become_edges() {
    let (svc, a) = setup();
    let mk = |path: &str, title: &str, body: &str| {
        svc.create_note(
            &a,
            NewNote {
                path: Some(path.into()),
                title: title.into(),
                body_md: body.into(),
                ..NewNote::default()
            },
        )
        .unwrap()
    };
    let links = |id| {
        let g = svc.neighbors(&a, NodeKind::Note, id, 1).unwrap();
        let mut l: Vec<String> = g
            .nodes
            .iter()
            .filter(|n| n.id != id)
            .map(|n| n.label.clone())
            .collect();
        l.sort();
        l
    };
    let b = mk("Projekte/B.md", "B", "");
    // Ziel existiert noch nicht: C wird beim Anlegen nachträglich verknüpft.
    let a_note = mk(
        "",
        "A",
        "Siehe [[B]], [[Projekte/B|alias]], [[C#Abschnitt]] und [[Fehlt]].",
    );
    assert_eq!(links(a_note.id), ["B"]);
    let c = mk("Archiv/", "C", "");
    assert_eq!(links(a_note.id), ["B", "C"]);
    assert_eq!(links(c.id), ["A"]);

    // Text ändern entfernt abgeleitete Links, explizite bleiben.
    let a_note = svc
        .update_note(
            &a,
            a_note.id,
            blossom_service::domain::NotePatch {
                body_md: Some("nur noch [[c]]".into()),
                links: Some(vec![b.path.as_str().into()]),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(links(a_note.id), ["B", "C"]);
    let a_note = svc
        .update_note(
            &a,
            a_note.id,
            blossom_service::domain::NotePatch {
                body_md: Some("leer".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(links(a_note.id), ["B"]);
    // Gelöschte Ziele verlieren den Link.
    svc.update_note(
        &a,
        a_note.id,
        blossom_service::domain::NotePatch {
            body_md: Some("[[C]]".into()),
            ..Default::default()
        },
    )
    .unwrap();
    svc.delete_note(&a, c.id, None).unwrap();
    assert_eq!(links(a_note.id), ["B"]);

    // Markdown-Links: relativ zum Ordner oder ab der Wurzel, URLs nicht.
    let d = mk(
        "Projekte/",
        "D",
        "[b](B.md) [a](Inbox/A.md#x) [web](https://x.de/y.md)",
    );
    assert_eq!(links(d.id), ["A", "B"]);
}

#[test]
fn main_graph_includes_code_nodes_and_inherits_cluster() {
    let (svc, a) = setup();
    // 3 ähnliche Notizen + Entität "Blossom", damit ein Themen-Cluster rund um "Blossom" entsteht.
    for i in 1..=3 {
        note(
            &svc,
            &a,
            "Projekte/",
            &format!("Blossom Note {i}"),
            &[],
            &["Blossom"],
        );
    }

    let cg = svc
        .import_code_graph(
            &a,
            blossom_service::ImportCodeGraph {
                name: "BlossomRepo",
                repo_url: None,
                project: Some("Blossom"),
                built_at_commit: Some("abc123"),
                json: br#"{"schema_version":1,"nodes":[{"id":"a","label":"a"},{"id":"b","label":"b"}],"links":[]}"#,
            },
        )
        .unwrap();

    let g = svc.graph(&a, &GraphQuery::default()).unwrap();
    let code_node = g
        .nodes
        .iter()
        .find(|n| n.kind == NodeKind::Code && n.id == cg.id)
        .expect("code node emitted in /graph");
    assert_eq!(code_node.label, "BlossomRepo");
    assert_eq!(code_node.detail.as_deref(), Some("2 Symbole"));
    assert_eq!(code_node.degree, 1);
    assert!(
        code_node.cluster.is_some(),
        "should inherit neighbor cluster"
    );
    assert!(
        g.edges
            .iter()
            .any(|e| e.src == cg.id && e.relation == "about"),
        "about edge present"
    );

    // Layer-Filter ohne `code` blendet Code-Nodes aus.
    let without_code = svc
        .graph(
            &a,
            &GraphQuery {
                layers: Some("notes,knowledge,entities".into()),
                ..GraphQuery::default()
            },
        )
        .unwrap();
    assert!(without_code.nodes.iter().all(|n| n.kind != NodeKind::Code));
}
