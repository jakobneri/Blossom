use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use blossom_service::{
    Error, MetricRow, MetricsConfig, SearchQuery, Service, Store,
    domain::{Actor, NewNote, Scope, Source},
};

fn setup(cfg: MetricsConfig) -> (Service, Actor, Arc<AtomicUsize>) {
    let wakes = Arc::new(AtomicUsize::new(0));
    let w = Arc::clone(&wakes);
    let svc = Service::new(Store::open_in_memory().unwrap()).with_metrics(cfg, move |_| {
        w.fetch_add(1, Ordering::Relaxed);
    });
    let owner = svc.ensure_owner("jakob@example.com").unwrap();
    let actor = Actor {
        owner_id: owner,
        client_id: None,
        source: Source::Web,
        scopes: vec![
            Scope::NotesRead,
            Scope::NotesWrite,
            Scope::KnowledgeRead,
            Scope::Admin,
        ],
        rights: Default::default(),
    };
    (svc, actor, wakes)
}

#[test]
fn stats_cover_requests_tools_and_searches() {
    let (svc, a, wakes) = setup(MetricsConfig::default());
    svc.create_note(
        &a,
        NewNote {
            title: "Tomaten".into(),
            body_md: "Tomaten brauchen Sonne".into(),
            ..NewNote::default()
        },
    )
    .unwrap();
    let q = |text: &str| SearchQuery {
        query: text.into(),
        ..SearchQuery::default()
    };
    svc.search(&a, &q("tomaten")).unwrap();
    svc.search(&a, &q("Tomaten ")).unwrap();
    svc.search(&a, &q("gurken")).unwrap();
    let who = Some((a.owner_id, None));
    for (ms, ok) in [(10, true), (20, true), (30, true), (400, false)] {
        svc.record(MetricRow::new("http", "GET /api/v1/notes", ms * 1000, ok).by(who));
    }
    svc.record(MetricRow::new("mcp", "search", 5000, true).by(who));
    assert_eq!(
        wakes.load(Ordering::Relaxed),
        1,
        "only the first event wakes the writer"
    );
    assert_eq!(svc.flush_metrics().unwrap(), 8);

    let s = svc.stats(&a, 7).unwrap();
    assert!(s.enabled);
    assert_eq!(s.overview.requests, 4);
    assert_eq!(s.overview.errors, 1);
    assert_eq!(s.overview.mcp_calls, 1);
    assert_eq!(s.overview.searches, 3);
    assert_eq!(s.endpoints[0].name, "GET /api/v1/notes");
    assert_eq!(s.endpoints[0].p50_ms, 30.0);
    assert_eq!(s.endpoints[0].max_ms, 400.0);
    assert_eq!(s.tools[0].name, "search");
    assert_eq!(s.search.count, 3);
    assert!((s.search.zero_hit_rate - 1.0 / 3.0).abs() < 1e-9);
    // Ohne Modell: keine Vektor-Suchen.
    assert_eq!(s.search.with_vectors, 0);
    assert_eq!(s.search.top[0].text, "tomaten");
    assert_eq!(s.search.top[0].count, 2);
    assert_eq!(s.search.zero_hits[0].text, "gurken");
    assert_eq!(s.search.recent[0].text, "gurken");
    assert_eq!(s.growth.notes, 1);
    assert_eq!(s.growth.per_day[0].notes, 1);
    assert_eq!(s.clients[0].name, "Web");
    assert_eq!(s.timeline.len(), 8);

    let hourly = svc.stats(&a, 1).unwrap();
    assert_eq!(hourly.timeline.len(), 25);
    assert_eq!(hourly.timeline.iter().map(|b| b.requests).sum::<u64>(), 4);

    let reader = Actor {
        scopes: vec![Scope::NotesRead],
        ..a.clone()
    };
    assert!(matches!(svc.stats(&reader, 7), Err(Error::Forbidden(_))));
}

#[test]
fn queries_can_stay_private_and_metrics_can_be_off() {
    let (svc, a, _) = setup(MetricsConfig {
        store_queries: false,
        ..MetricsConfig::default()
    });
    svc.search(
        &a,
        &SearchQuery {
            query: "geheim".into(),
            ..SearchQuery::default()
        },
    )
    .unwrap();
    svc.flush_metrics().unwrap();
    let s = svc.stats(&a, 1).unwrap();
    assert_eq!(s.search.count, 1);
    assert_eq!(s.search.avg_query_chars, 6.0);
    assert!(s.search.recent.is_empty() && s.search.top.is_empty());

    let (off, a, wakes) = setup(MetricsConfig {
        enabled: false,
        ..MetricsConfig::default()
    });
    off.record(MetricRow::new("http", "x", 1, true));
    assert_eq!(wakes.load(Ordering::Relaxed), 0);
    assert_eq!(off.flush_metrics().unwrap(), 0);
    assert!(!off.stats(&a, 7).unwrap().enabled);
}

#[test]
fn old_rows_are_compacted_to_days() {
    let (svc, a, _) = setup(MetricsConfig::default());
    let old = blossom_service::domain::now() - 40 * 86_400_000;
    for ok in [true, false, true] {
        svc.record(MetricRow {
            ts: old,
            ..MetricRow::new("http", "GET /api/v1/notes", 2000, ok).by(Some((a.owner_id, None)))
        });
    }
    svc.flush_metrics().unwrap();
    let s = svc.stats(&a, 30).unwrap();
    assert_eq!(s.overview.requests, 0, "raw rows are gone");
    assert_eq!(s.history.len(), 1);
    assert_eq!(s.history[0].requests, 3);
    assert_eq!(s.history[0].errors, 1);
}
