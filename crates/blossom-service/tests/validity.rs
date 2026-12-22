use std::time::Duration;

use blossom_embed::{EmbedModel, HashEmbedder};
use blossom_service::{
    EdgeConfidence, Error, GraphQuery, KnowledgeQuery, SearchQuery, Service, SimilarSettings,
    Store,
    domain::{
        Actor, EdgeOrigin, EntityRef, NewKnowledge, NodeKind, REL_SUPERSEDES, Scope, Source, now,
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
            Scope::Admin,
        ],
        rights: Default::default(),
    };
    (svc, actor)
}

fn setup_with_embedder(related_threshold: f64, duplicate_threshold: f64) -> (Service, Actor) {
    let model = Arc::new(EmbedModel::new(Duration::from_secs(60), || {
        Ok(Box::new(HashEmbedder))
    }));
    let svc = Service::new(Store::open_in_memory().unwrap()).with_embedder(
        model,
        SimilarSettings {
            k: 5,
            threshold: 0.5,
            duplicate_threshold,
            related_threshold,
        },
    );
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
            Scope::Admin,
        ],
        rights: Default::default(),
    };
    (svc, actor)
}

use std::sync::Arc;

fn ent(name: &str) -> EntityRef {
    EntityRef {
        name: name.into(),
        entity_type: None,
    }
}

#[test]
fn validity_filters_recall_search_and_dedupe_but_marks_graph() {
    let (svc, a) = setup();
    let ts = now();

    let valid = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Solaranlage produziert aktuell Strom.".into(),
                valid_from: Some(ts - 10_000),
                valid_to: Some(ts + 60_000),
                entities: vec![ent("Solaranlage")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    let expired = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Solaranlage Wechselrichter ist defekt.".into(),
                valid_to: Some(ts - 1),
                entities: vec![ent("Solaranlage")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    let future = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Solaranlage bekommt neuen Speicher im Sommer.".into(),
                valid_from: Some(ts + 60_000),
                entities: vec![ent("Solaranlage")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // recall liefert nur gültiges Agent-Wissen.
    let recalled = svc.recall(&a, "Solaranlage", None).unwrap();
    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0].id, valid.id);

    // search ohne include_expired schließt abgelaufene und zukünftige in SQL aus.
    let hits = svc
        .search(
            &a,
            &SearchQuery {
                query: "Solaranlage".into(),
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, valid.id);
    assert_eq!(hits[0].expired, None);

    // search mit include_expired: true liefert abgelaufene mit expired = Some(true).
    let hits_all = svc
        .search(
            &a,
            &SearchQuery {
                query: "Solaranlage".into(),
                include_expired: true,
                ..SearchQuery::default()
            },
        )
        .unwrap();
    let exp_hit = hits_all.iter().find(|h| h.id == expired.id).unwrap();
    assert_eq!(exp_hit.expired, Some(true));
    let val_hit = hits_all.iter().find(|h| h.id == valid.id).unwrap();
    assert_eq!(val_hit.expired, None);

    // Dubletten-Schutz vergleicht nur mit gültigen Einträgen: identischer Text eines
    // abgelaufenen (oder zukünftigen) Eintrags wird neu angelegt.
    let re_added = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Solaranlage Wechselrichter ist defekt.".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(re_added.duplicate.is_none());
    assert_ne!(re_added.knowledge.id, expired.id);

    let re_future = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Solaranlage bekommt neuen Speicher im Sommer.".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(re_future.duplicate.is_none());
    assert_ne!(re_future.knowledge.id, future.id);

    // /graph behält abgelaufene Einträge sichtbar, markiert mit expired = Some(true).
    let g = svc.graph(&a, &GraphQuery::default()).unwrap();
    let g_exp = g.nodes.iter().find(|n| n.id == expired.id).unwrap();
    assert_eq!(g_exp.expired, Some(true));
    let g_val = g.nodes.iter().find(|n| n.id == valid.id).unwrap();
    assert_eq!(g_val.expired, None);

    // Nachbarschaft (/neighbors) markiert abgelaufene Wissensknoten ebenfalls.
    let entity = svc.get_entity(&a, "Solaranlage").unwrap().entity;
    let nb = svc.neighbors(&a, NodeKind::Entity, entity.id, 1).unwrap();
    let nb_exp = nb.nodes.iter().find(|n| n.id == expired.id).unwrap();
    assert_eq!(nb_exp.expired, Some(true));
}

#[test]
fn validity_filters_vector_search_and_dedupe_in_sql() {
    let (svc, a) = setup_with_embedder(0.7, 0.85);
    let ts = now();

    let expired = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Jakob nutzt im Projekt Blossom aktuell Port 8080".into(),
                valid_to: Some(ts - 1),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    while svc.embed_pending().unwrap() > 0 {}

    // Ohne include_expired: Vektor-Suche schließt abgelaufenen Eintrag in SQL aus.
    let hits = svc
        .search(
            &a,
            &SearchQuery {
                query: "Blossom Port".into(),
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert!(hits.is_empty());

    // Mit include_expired: wird gefunden und trägt expired = Some(true).
    let hits = svc
        .search(
            &a,
            &SearchQuery {
                query: "Blossom Port".into(),
                include_expired: true,
                ..SearchQuery::default()
            },
        )
        .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, expired.id);
    assert_eq!(hits[0].expired, Some(true));

    // Near-Duplicate gegen abgelaufenen Eintrag greift nicht.
    let added = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Jakob nutzt im Projekt Blossom aktuell Port 8081".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(added.duplicate.is_none());
    assert_ne!(added.knowledge.id, expired.id);
}

#[test]
fn supersedes_updates_old_in_one_transaction_and_links_graph() {
    let (svc, agent) = setup();
    let old = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Blossom läuft lokal auf Port 8081.".into(),
                entities: vec![ent("Blossom")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    let new_res = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Blossom läuft lokal jetzt auf Port 8161.".into(),
                entities: vec![ent("Blossom")],
                supersedes: Some(old.id),
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(new_res.duplicate.is_none());
    let new = new_res.knowledge;

    // Alter Eintrag: valid_to gesetzt, Version erhöht, Revision + Audit geschrieben.
    let old_detail = svc.get_knowledge(&agent, old.id).unwrap();
    assert!(old_detail.valid_to.is_some());
    assert_eq!(old_detail.version, 2);
    assert_eq!(
        old_detail.superseded_by.as_ref().map(|r| r.id),
        Some(new.id)
    );
    assert!(
        old_detail
            .superseded_by
            .as_ref()
            .unwrap()
            .preview
            .contains("8161")
    );
    assert!(old_detail.supersedes.is_none());

    let new_detail = svc.get_knowledge(&agent, new.id).unwrap();
    assert_eq!(new_detail.supersedes.as_ref().map(|r| r.id), Some(old.id));
    assert!(
        new_detail
            .supersedes
            .as_ref()
            .unwrap()
            .preview
            .contains("8081")
    );
    assert!(new_detail.superseded_by.is_none());

    let revs = svc.knowledge_revisions(&agent, old.id).unwrap();
    assert_eq!(revs.len(), 2);
    assert!(revs[0].snapshot.valid_to.is_some());
    assert!(revs[1].snapshot.valid_to.is_none());

    let audits: Vec<String> = svc
        .list_audit(&agent, None, None)
        .unwrap()
        .into_iter()
        .map(|e| e.action)
        .collect();
    assert!(audits.contains(&"knowledge.supersede".to_owned()));
    assert!(audits.contains(&"knowledge.create".to_owned()));
    assert!(audits.contains(&"edge.create".to_owned()));

    // get_entity liefert beide Verweise.
    let ent_detail = svc.get_entity(&agent, "Blossom").unwrap();
    let ent_old = ent_detail
        .knowledge
        .iter()
        .find(|k| k.id == old.id)
        .unwrap();
    assert_eq!(ent_old.superseded_by.as_ref().map(|r| r.id), Some(new.id));
    let ent_new = ent_detail
        .knowledge
        .iter()
        .find(|k| k.id == new.id)
        .unwrap();
    assert_eq!(ent_new.supersedes.as_ref().map(|r| r.id), Some(old.id));

    // recall & search (ohne include_expired) zeigen nur noch den neuen Fakt.
    let recalled = svc.recall(&agent, "Blossom Port", None).unwrap();
    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0].id, new.id);

    // Graph-Analyse (ADR 0009): supersedes zählt als stated und wird von affected/shortest_path traversiert.
    assert_eq!(
        EdgeConfidence::from_edge(REL_SUPERSEDES, EdgeOrigin::Agent),
        EdgeConfidence::Stated
    );
    assert_eq!(
        EdgeConfidence::from_edge(REL_SUPERSEDES, EdgeOrigin::User),
        EdgeConfidence::Stated
    );
    let exp = svc.explain_node(&agent, &new.id.to_string()).unwrap();
    let sup_group = exp
        .groups
        .iter()
        .find(|g| g.relation == REL_SUPERSEDES)
        .expect("supersedes group in explain_node");
    assert_eq!(sup_group.confidence, EdgeConfidence::Stated);
    assert_eq!(sup_group.edges[0].node.id, old.id);

    let aff = svc.affected(&agent, &new.id.to_string(), Some(1)).unwrap();
    assert!(
        aff.layers[0].nodes.iter().any(|n| n.node.id == old.id),
        "affected must follow supersedes"
    );
    let path = svc
        .shortest_path(&agent, &new.id.to_string(), &old.id.to_string(), Some(2))
        .unwrap();
    assert!(path.found);
    assert_eq!(path.hops, 1);
    assert_eq!(path.steps[0].relation, REL_SUPERSEDES);
}

#[test]
fn supersedes_errors_return_404_or_409_and_insert_nothing() {
    let (svc, agent) = setup();
    let stranger = Actor {
        owner_id: svc.ensure_owner("stranger@example.com").unwrap(),
        ..agent.clone()
    };

    let foreign = svc
        .add_knowledge(
            &stranger,
            NewKnowledge {
                content: "Fremdes Wissen".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    let deleted = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Gelöschtes Wissen".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    svc.forget_knowledge(&agent, deleted.id, None).unwrap();

    let expired = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Bereits abgelaufenes Wissen".into(),
                valid_to: Some(now() - 1000),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    let before_count = svc
        .list_knowledge(
            &agent,
            &KnowledgeQuery {
                include_deleted: true,
                ..KnowledgeQuery::default()
            },
        )
        .unwrap()
        .len();

    // Fremder Besitzer -> 404 (NotFound), nichts angelegt.
    assert!(matches!(
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: "Versuch 1".into(),
                supersedes: Some(foreign.id),
                ..NewKnowledge::default()
            }
        ),
        Err(Error::NotFound)
    ));
    // Fehlende ID -> 404.
    assert!(matches!(
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: "Versuch 2".into(),
                supersedes: Some(blossom_service::domain::Id::new()),
                ..NewKnowledge::default()
            }
        ),
        Err(Error::NotFound)
    ));
    // Gelöschter Eintrag -> 404.
    assert!(matches!(
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: "Versuch 3".into(),
                supersedes: Some(deleted.id),
                ..NewKnowledge::default()
            }
        ),
        Err(Error::NotFound)
    ));
    // Bereits abgelaufen -> 409 Conflict, nichts angelegt.
    assert!(matches!(
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: "Versuch 4".into(),
                supersedes: Some(expired.id),
                ..NewKnowledge::default()
            }
        ),
        Err(Error::Conflict { .. })
    ));

    let after_count = svc
        .list_knowledge(
            &agent,
            &KnowledgeQuery {
                include_deleted: true,
                ..KnowledgeQuery::default()
            },
        )
        .unwrap()
        .len();
    assert_eq!(before_count, after_count);
}

#[test]
fn related_facts_without_embedding_model_and_empty_on_duplicate() {
    let (svc, a) = setup();
    let ts = now();

    // 4 passende Einträge + 1 abgelaufener + 1 anderes Thema + 1 andere Entität
    let mut matching_ids = Vec::new();
    for port in [8080, 8081, 8082, 8083] {
        let k = svc
            .add_knowledge(
                &a,
                NewKnowledge {
                    content: format!("Blossom nutzt Port {port} im Heimnetz."),
                    entities: vec![ent("Blossom")],
                    ..NewKnowledge::default()
                },
            )
            .unwrap()
            .knowledge;
        matching_ids.push(k.id);
    }
    let expired = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Blossom nutzt Port 7000 im Heimnetz.".into(),
                valid_to: Some(ts - 1),
                entities: vec![ent("Blossom")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    let unrelated_topic = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Blossom ist vollständig in Rust geschrieben.".into(),
                entities: vec![ent("Blossom")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    let other_entity = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Caddy nutzt Port 443 im Heimnetz.".into(),
                entities: vec![ent("Caddy")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    let added = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Blossom nutzt Port 9090 im Heimnetz.".into(),
                entities: vec![ent("Blossom")],
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(added.duplicate.is_none());
    assert_eq!(
        added.related.len(),
        3,
        "limit max 3 hits: {:?}",
        added.related
    );
    assert!(added.hint.as_deref().unwrap().contains("supersedes"));
    for r in &added.related {
        assert!(matching_ids.contains(&r.id));
        assert_eq!(r.similarity, None);
        assert_eq!(r.shared_entities, vec!["Blossom"]);
        assert_ne!(r.id, expired.id);
        assert_ne!(r.id, unrelated_topic.id);
        assert_ne!(r.id, other_entity.id);
    }

    // Bei Dublette bleibt related leer und hint fehlt.
    let dup = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Blossom nutzt Port 9090 im Heimnetz!".into(),
                entities: vec![ent("Blossom")],
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(dup.duplicate.is_some());
    assert!(dup.related.is_empty());
    assert!(dup.hint.is_none());
}

#[test]
fn related_facts_with_embedding_model_respects_threshold_band_and_duplicate() {
    let (svc, a) = setup_with_embedder(0.70, 0.95);
    let ts = now();

    // 7 gemeinsame Wörter / 8 Wörter => Kosinus ~0.75 (liegt in [0.70, 0.95)).
    let near = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Jakob trinkt morgens gerne schwarzen Kaffee mit Hafermilch".into(),
                entities: vec![ent("Jakob")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // Abgelaufener Eintrag darf nicht gemeldet werden.
    let _expired = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Jakob trinkt morgens gerne schwarzen Kaffee mit Sojamilch".into(),
                valid_to: Some(ts - 10),
                entities: vec![ent("Jakob")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // Geringe Ähnlichkeit (< 0.70) darf nicht gemeldet werden.
    let _far = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Jakob pflegt Tomaten Zucchini Basilikum Garten Beet".into(),
                entities: vec![ent("Jakob")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    while svc.embed_pending().unwrap() > 0 {}

    let added = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Jakob trinkt morgens gerne schwarzen Kaffee mit Mandelmilch".into(),
                entities: vec![ent("Jakob")],
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(added.duplicate.is_none());
    assert_eq!(added.related.len(), 1);
    assert_eq!(added.related[0].id, near.id);
    let sim = added.related[0].similarity.expect("embedding similarity");
    assert!((0.70..0.95).contains(&sim), "sim={sim}");
    assert_eq!(added.related[0].shared_entities, vec!["Jakob"]);
    assert!(added.hint.is_some());

    while svc.embed_pending().unwrap() > 0 {}

    // Bei Dublette (>= 0.95) wird kein related gemeldet.
    let dup = svc
        .add_knowledge(
            &a,
            NewKnowledge {
                content: "Jakob trinkt morgens gerne schwarzen Kaffee mit Mandelmilch".into(),
                entities: vec![ent("Jakob")],
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    assert!(dup.duplicate.is_some());
    assert!(dup.related.is_empty());
    assert!(dup.hint.is_none());
}
