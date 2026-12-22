use std::{collections::HashSet, sync::Arc, time::Duration};

use blossom_embed::{EmbedModel, HashEmbedder};
use blossom_service::{
    Error, MAINTENANCE_CAP, Service, SimilarSettings, Store,
    domain::{Actor, EntityRef, KnowledgePatch, NewKnowledge, Scope, Source, now},
};

fn setup_with_embedder(
    k: usize,
    related_threshold: f64,
    duplicate_threshold: f64,
) -> (Service, Actor) {
    let model = Arc::new(EmbedModel::new(Duration::from_secs(60), || {
        Ok(Box::new(HashEmbedder))
    }));
    let svc = Service::new(Store::open_in_memory().unwrap()).with_embedder(
        model,
        SimilarSettings {
            k,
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

fn ent(name: &str) -> EntityRef {
    EntityRef {
        name: name.into(),
        entity_type: None,
    }
}

#[test]
fn maintenance_report_covers_all_sections_and_filters() {
    let (svc, agent) = setup_with_embedder(10, 0.70, 0.95);
    let stranger = Actor {
        owner_id: svc.ensure_owner("stranger@example.com").unwrap(),
        ..agent.clone()
    };
    let ts = now();

    // 1. Mögliche Duplikate: zwei gültige Einträge mit identischem Text (allow_duplicate).
    let dup_a = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Alpha Beta Gamma Delta Epsilon Zeta Eta Theta".into(),
                allow_duplicate: true,
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    let dup_b = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Alpha Beta Gamma Delta Epsilon Zeta Eta Theta".into(),
                allow_duplicate: true,
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    // Abgelaufenes Duplikat darf nicht gemeldet werden.
    let _dup_expired = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Alpha Beta Gamma Delta Epsilon Zeta Eta Theta".into(),
                allow_duplicate: true,
                valid_to: Some(ts - 1_000),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // 2. Mögliche Konflikte: gleiche Entität, Ähnlichkeit in [0.70, 0.95), kein supersedes.
    let conf_a = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Jakob trinkt morgens gerne schwarzen Kaffee mit Hafermilch".into(),
                entities: vec![ent("Kaffee")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    let conf_b = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Jakob trinkt morgens gerne schwarzen Kaffee mit Mandelmilch".into(),
                entities: vec![ent("Kaffee")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // Gleiche Ähnlichkeit OHNE gemeinsame Entität -> kein Konflikt.
    let _no_shared_a = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Montags steht mittags immer frische Gemüsesuppe auf dem Herd".into(),
                entities: vec![ent("Montag")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    let _no_shared_b = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Montags steht mittags immer frische Gemüsesuppe auf dem Tisch".into(),
                entities: vec![ent("Dienstag")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // Bereits per supersedes verknüpfte Einträge -> alter Eintrag unter expired mit superseded_by,
    // und kein Konflikt.
    let sup_old = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Blossom Server nutzt lokal Port 8081 im Heimnetzwerk".into(),
                entities: vec![ent("Blossom")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    let sup_new = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Blossom Server nutzt lokal Port 8161 im Heimnetzwerk".into(),
                entities: vec![ent("Blossom")],
                supersedes: Some(sup_old.id),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // Abgelaufener Eintrag älter als 90 Tage darf NICHT in expired erscheinen.
    let _too_old = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Uralter abgelaufener Fakt vor über neunzig Tagen".into(),
                valid_to: Some(ts - 95 * 24 * 60 * 60 * 1000),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;

    // 4. Verwaiste Entität: anlegen und einzige Kante wieder entfernen.
    let orphan_holder = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Temporärer Hinweis für eine bald verwaiste Entität".into(),
                entities: vec![ent("VerwaistTest")],
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    svc.update_knowledge(
        &agent,
        orphan_holder.id,
        KnowledgePatch {
            version: Some(orphan_holder.version),
            entities: Some(Vec::new()),
            ..KnowledgePatch::default()
        },
    )
    .unwrap();

    // 5. Merge-Vorschläge: ähnliche Entitätsnamen.
    svc.add_knowledge(
        &agent,
        NewKnowledge {
            content: "Hinweis zu Blossom2".into(),
            entities: vec![ent("Blossom2")],
            ..NewKnowledge::default()
        },
    )
    .unwrap();

    // Fremder Besitzer darf nicht im Bericht auftauchen.
    svc.add_knowledge(
        &stranger,
        NewKnowledge {
            content: "Fremdes Wissen".into(),
            valid_to: Some(ts - 1000),
            entities: vec![ent("FremdEntitaet")],
            ..NewKnowledge::default()
        },
    )
    .unwrap();

    while svc.embed_pending().unwrap() > 0 {}

    let report = svc.maintenance_report(&agent).unwrap();

    // Duplikat-Paar genau einmal enthalten.
    assert_eq!(report.possible_duplicates.total, 1);
    assert_eq!(report.possible_duplicates.items.len(), 1);
    let d = &report.possible_duplicates.items[0];
    let dup_ids: HashSet<_> = [d.a.id, d.b.id].into_iter().collect();
    assert_eq!(dup_ids, HashSet::from([dup_a.id, dup_b.id]));
    assert!(d.similarity >= 0.95);

    // Konflikt-Paar genau einmal enthalten, mit gemeinsamer Entität.
    assert_eq!(report.possible_conflicts.total, 1);
    assert_eq!(report.possible_conflicts.items.len(), 1);
    let c = &report.possible_conflicts.items[0];
    let conf_ids: HashSet<_> = [c.a.id, c.b.id].into_iter().collect();
    assert_eq!(conf_ids, HashSet::from([conf_a.id, conf_b.id]));
    assert_eq!(c.shared_entities, vec!["Kaffee"]);
    assert!((0.70..0.95).contains(&c.similarity));

    // Abgelaufen (nur <= 90 Tage): sup_old (mit superseded_by -> sup_new) + _dup_expired.
    assert_eq!(report.expired.total, 2);
    let sup_entry = report
        .expired
        .items
        .iter()
        .find(|k| k.id == sup_old.id)
        .expect("superseded entry in expired");
    assert_eq!(
        sup_entry.superseded_by.as_ref().map(|r| r.id),
        Some(sup_new.id)
    );

    // Verwaiste Entität.
    assert_eq!(report.orphan_entities.total, 1);
    assert_eq!(report.orphan_entities.items[0].name, "VerwaistTest");

    // Merge-Vorschläge ("Blossom" <-> "Blossom2").
    assert!(report.merge_suggestions.total >= 1);
    assert!(report.merge_suggestions.items.iter().any(|m| {
        (m.a.name == "Blossom" && m.b.name == "Blossom2")
            || (m.a.name == "Blossom2" && m.b.name == "Blossom")
    }));

    // Berechtigungsprüfung: ohne knowledge:read -> 403 Forbidden.
    let no_read = Actor {
        scopes: vec![Scope::NotesRead],
        ..agent
    };
    assert!(matches!(
        svc.maintenance_report(&no_read),
        Err(Error::Forbidden(Scope::KnowledgeRead))
    ));
}

#[test]
fn maintenance_report_caps_each_list_at_50_and_reports_total() {
    let (svc, agent) = setup_with_embedder(60, 0.70, 0.95);
    let ts = now();

    // 12 identische Einträge -> 12 * 11 / 2 = 66 Duplikat-Paare (> 50).
    for _ in 0..12 {
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: "Identisches Duplikat Satz Eins Zwei Drei Vier Fuenf Sechs".into(),
                allow_duplicate: true,
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    }

    // 12 verwandte Einträge mit gemeinsamer Entität -> 66 Konflikt-Paare (> 50).
    for i in 0..12 {
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: format!("Jakob trinkt morgens gerne schwarzen Kaffee mit ZutatNr{i:02}"),
                entities: vec![ent("Kaffee")],
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    }

    // 55 abgelaufene Einträge innerhalb der letzten 90 Tage.
    for i in 0..55 {
        svc.add_knowledge(
            &agent,
            NewKnowledge {
                content: format!("Abgelaufener Eintrag Nummer {i}"),
                valid_to: Some(ts - 1_000 - i * 1_000),
                ..NewKnowledge::default()
            },
        )
        .unwrap();
    }

    // 55 verwaiste Entitäten (in Blöcken auf ein Wissen gesetzt und wieder entfernt).
    let holder = svc
        .add_knowledge(
            &agent,
            NewKnowledge {
                content: "Halter für viele Entitäten".into(),
                entities: (0..55).map(|i| ent(&format!("OrphanCap{i:02}"))).collect(),
                ..NewKnowledge::default()
            },
        )
        .unwrap()
        .knowledge;
    svc.update_knowledge(
        &agent,
        holder.id,
        KnowledgePatch {
            version: Some(holder.version),
            entities: Some(Vec::new()),
            ..KnowledgePatch::default()
        },
    )
    .unwrap();

    while svc.embed_pending().unwrap() > 0 {}

    let report = svc.maintenance_report(&agent).unwrap();
    assert_eq!(report.possible_duplicates.items.len(), MAINTENANCE_CAP);
    assert!(report.possible_duplicates.total > MAINTENANCE_CAP);
    assert_eq!(report.possible_conflicts.items.len(), MAINTENANCE_CAP);
    assert!(report.possible_conflicts.total > MAINTENANCE_CAP);
    assert_eq!(report.expired.items.len(), MAINTENANCE_CAP);
    assert_eq!(report.expired.total, 55);
    assert_eq!(report.orphan_entities.items.len(), MAINTENANCE_CAP);
    assert_eq!(report.orphan_entities.total, 55);
}
