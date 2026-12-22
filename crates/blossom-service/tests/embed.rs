use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use blossom_embed::{EmbedModel, HashEmbedder};
use blossom_service::{
    EmbedModelState, GraphQuery, SearchQuery, Service, SimilarSettings, Store,
    domain::{Actor, NewKnowledge, NewNote, NodeKind, NotePatch, Scope, Source},
};

fn setup() -> (Service, Actor, Arc<AtomicU32>) {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let model = Arc::new(EmbedModel::new(Duration::from_secs(60), || {
        Ok(Box::new(HashEmbedder))
    }));
    let svc = Service::new(Store::open_in_memory().unwrap())
        .with_embedder(
            model,
            SimilarSettings {
                k: 5,
                threshold: 0.5,
                duplicate_threshold: 0.8,
                related_threshold: 0.6,
            },
        )
        .with_change_hook(move || {
            c.fetch_add(1, Ordering::SeqCst);
        });
    let owner = svc.ensure_owner("jakob@example.com").unwrap();
    let actor = Actor {
        owner_id: owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    (svc, actor, calls)
}

fn note(title: &str, body: &str) -> NewNote {
    NewNote {
        title: title.into(),
        body_md: body.into(),
        ..NewNote::default()
    }
}

fn drain(svc: &Service) -> usize {
    let mut total = 0;
    loop {
        let n = svc.embed_pending().unwrap();
        if n == 0 {
            return total;
        }
        total += n;
    }
}

#[test]
fn embeds_and_links_similar_notes() {
    let (svc, a, calls) = setup();
    let g1 = svc
        .create_note(&a, note("Garten", "Tomaten Basilikum Zucchini Gurken Beet"))
        .unwrap();
    let g2 = svc
        .create_note(
            &a,
            note("Beet", "Tomaten Basilikum Zucchini Kartoffeln Beet"),
        )
        .unwrap();
    let other = svc
        .create_note(
            &a,
            note("Steuer", "Einkommensteuer Erklärung Frist Finanzamt"),
        )
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    assert_eq!(svc.health().embedded_chunks, Some((0, 3)));

    assert_eq!(drain(&svc), 3);
    let h = svc.health();
    assert_eq!(h.embedded_chunks, Some((3, 3)));
    assert_eq!(h.embed_model, EmbedModelState::Loaded);

    // similar: Gartennotizen hängen zusammen, Steuer nicht.
    let edges = svc.similar_of(&a, NodeKind::Note, g1.id).unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].dst_id, g2.id);
    assert!(edges[0].weight >= 0.5);
    assert!(
        svc.similar_of(&a, NodeKind::Note, other.id)
            .unwrap()
            .is_empty()
    );

    // Hybride Suche liefert weiter Volltext-Treffer mit Fundstelle.
    let hits = svc
        .search(
            &a,
            &SearchQuery {
                query: "zucchini".into(),
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert_eq!(hits.len(), 2);
    assert!(hits[0].snippet.contains("**Zucchini**"));

    // Änderung invalidiert den Vektor, der Worker rechnet neu.
    svc.update_note(
        &a,
        g2.id,
        NotePatch {
            body_md: Some("Einkommensteuer Erklärung Frist Finanzamt Beleg".into()),
            ..NotePatch::default()
        },
    )
    .unwrap();
    assert_eq!(svc.health().embedded_chunks, Some((2, 3)));
    assert_eq!(drain(&svc), 1);
    let edges = svc.similar_of(&a, NodeKind::Note, g2.id).unwrap();
    assert_eq!(edges[0].dst_id, other.id);

    // Löschen entfernt Chunks, Vektoren und eigene similar-Kanten.
    svc.delete_note(&a, g2.id, None).unwrap();
    assert_eq!(svc.health().embedded_chunks, Some((2, 2)));
    assert!(
        svc.similar_of(&a, NodeKind::Note, g2.id)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn without_model_search_is_fulltext_only() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let owner = svc.ensure_owner("x@example.com").unwrap();
    let a = Actor {
        owner_id: owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![Scope::Admin],
        rights: Default::default(),
    };
    svc.create_note(&a, note("A", "hallo welt")).unwrap();
    assert_eq!(svc.embed_pending().unwrap(), 0);
    assert_eq!(svc.health().embed_model, EmbedModelState::Disabled);
    let hits = svc
        .search(
            &a,
            &SearchQuery {
                query: "welt".into(),
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert_eq!(hits.len(), 1);
}

#[test]
fn add_knowledge_reports_near_duplicates_by_embedding() {
    let (svc, a, _) = setup();
    let fact = |content: &str| NewKnowledge {
        content: content.into(),
        ..NewKnowledge::default()
    };
    let first = svc
        .add_knowledge(
            &a,
            fact("Jakob trinkt morgens gerne schwarzen Kaffee ohne Zucker"),
        )
        .unwrap();
    assert!(first.duplicate.is_none());
    drain(&svc);

    let again = svc
        .add_knowledge(
            &a,
            fact("Morgens trinkt Jakob gerne Kaffee schwarz ohne Zucker"),
        )
        .unwrap();
    let dup = again.duplicate.expect("near duplicate");
    assert_eq!(dup.reason, "embedding");
    assert!(
        dup.similarity >= 0.8 && dup.similarity < 1.0,
        "{}",
        dup.similarity
    );
    assert_eq!(again.knowledge.id, first.knowledge.id);

    let other = svc
        .add_knowledge(
            &a,
            fact("Die Steuererklärung ist bis Juli beim Finanzamt fällig"),
        )
        .unwrap();
    assert!(other.duplicate.is_none());
    assert_ne!(other.knowledge.id, first.knowledge.id);
}

#[test]
fn suggests_tags_folder_and_links_from_similar_notes() {
    let (svc, a, _) = setup();
    let make = |title: &str, path: &str, tags: &[&str], body: &str| NewNote {
        title: title.into(),
        path: Some(path.into()),
        tags: tags.iter().map(|t| t.to_string()).collect(),
        body_md: body.into(),
        ..NewNote::default()
    };
    svc.create_note(
        &a,
        make(
            "Tomaten",
            "Garten/",
            &["garten", "gemuese"],
            "Tomaten Basilikum Zucchini Gurken Beet Kompost",
        ),
    )
    .unwrap();
    let linked = svc
        .create_note(
            &a,
            make(
                "Zucchini",
                "Garten/",
                &["garten"],
                "Tomaten Basilikum Zucchini Gurken Beet Mulch",
            ),
        )
        .unwrap();
    svc.create_note(
        &a,
        make(
            "Steuer",
            "Finanzen/",
            &["steuer"],
            "Einkommensteuer Erklärung Frist Finanzamt",
        ),
    )
    .unwrap();
    let new = svc
        .create_note(
            &a,
            make(
                "Beet",
                "Inbox/",
                &[],
                "Tomaten Basilikum Zucchini Gurken Beet Erde [[Zucchini]]",
            ),
        )
        .unwrap();
    // Ohne Vektoren noch keine Vorschläge.
    let s = svc.note_suggestions(&a, new.id).unwrap();
    assert_eq!((s.based_on, s.tags.len(), s.links.len()), (0, 0, 0));
    assert!(s.folder.is_none());

    drain(&svc);
    let s = svc.note_suggestions(&a, new.id).unwrap();
    assert_eq!(s.based_on, 2);
    let tags: Vec<&str> = s.tags.iter().map(|t| t.tag.as_str()).collect();
    assert_eq!(tags, ["garten", "gemuese"]);
    assert_eq!(s.tags[0].notes, 2);
    assert_eq!(s.folder.as_ref().map(|f| f.path.as_str()), Some("Garten"));
    // Die schon verlinkte Notiz wird nicht noch einmal vorgeschlagen.
    assert_eq!(s.links.len(), 1);
    assert_eq!(s.links[0].title, "Tomaten");
    assert!(s.links.iter().all(|l| l.id != linked.id));
}

#[test]
fn graph_groups_similar_notes_into_clusters() {
    let (svc, a, _) = setup();
    let garden = "Tomaten Basilikum Zucchini Gurken Beet Kompost";
    let tax = "Einkommensteuer Erklärung Frist Finanzamt Belege Werbungskosten";
    let mut ids = Vec::new();
    for (i, body) in [garden, garden, garden, tax, tax, tax].iter().enumerate() {
        let n = svc
            .create_note(&a, note(&format!("N{i}"), &format!("{body} Variante{i}")))
            .unwrap();
        ids.push(n.id);
    }
    svc.create_note(&a, note("Allein", "Quantenphysik Teilchen Welle"))
        .unwrap();
    drain(&svc);
    let g = svc.graph(&a, &GraphQuery::default()).unwrap();
    assert_eq!(g.clusters.len(), 2, "{:?}", g.clusters);
    assert!(g.clusters.iter().all(|c| c.size == 3));
    let of = |id| g.nodes.iter().find(|n| n.id == id).unwrap().cluster;
    assert!(of(ids[0]).is_some());
    assert_eq!(of(ids[0]), of(ids[2]));
    assert_eq!(of(ids[3]), of(ids[5]));
    assert_ne!(of(ids[0]), of(ids[3]));
    let alone = g.nodes.iter().find(|n| n.label == "Allein").unwrap();
    assert_eq!(alone.cluster, None);
    // Deterministisch: gleiche Anfrage, gleiche Cluster.
    let again = svc.graph(&a, &GraphQuery::default()).unwrap();
    assert_eq!(
        g.nodes.iter().map(|n| n.cluster).collect::<Vec<_>>(),
        again.nodes.iter().map(|n| n.cluster).collect::<Vec<_>>()
    );
}
