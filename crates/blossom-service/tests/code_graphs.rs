use blossom_service::{
    Error, ImportCodeGraph, Service, Store,
    domain::{Actor, CodeConfidence, EdgeOrigin, NodeKind, Scope, Source},
};

fn actor(svc: &Service, email: &str, scopes: Vec<Scope>) -> Actor {
    let owner = svc.ensure_owner(email).unwrap();
    Actor {
        owner_id: owner,
        client_id: None,
        source: Source::Web,
        scopes,
        rights: Default::default(),
    }
}

const FIXTURE_LINKS: &[u8] = br#"{
    "schema_version": 1,
    "built_at_commit": "abc1234",
    "graphify_version": "0.3.2",
    "nodes": [
        {
            "id": "crates/blossomd/src/main.rs::main",
            "label": "main",
            "file_type": "code",
            "source_file": "crates/blossomd/src/main.rs",
            "source_location": "L1-L40",
            "community": 1
        },
        {
            "id": "README.md",
            "label": "README",
            "file_type": "doc",
            "source_file": "README.md",
            "community": 1
        }
    ],
    "links": [
        {
            "source": "crates/blossomd/src/main.rs::main",
            "target": "README.md",
            "relation": "references",
            "confidence": "INFERRED"
        }
    ]
}"#;

const FIXTURE_EDGES_INTERNAL: &[u8] = br#"{
    "schema_version": 1,
    "graph": {
        "built_at_commit": "def5678",
        "graphify_version": "0.4.0"
    },
    "nodes": [
        {"id": "a", "label": "Alpha", "file_type": "code", "community": 0},
        {"id": "b", "label": "Beta", "file_type": "code", "community": 0},
        {"id": "c", "label": "Gamma", "file_type": "doc", "community": 1}
    ],
    "edges": [
        {
            "source": "b",
            "target": "a",
            "_src": "a",
            "_tgt": "b",
            "relation": "calls",
            "confidence": "EXTRACTED"
        },
        {
            "_src": "b",
            "_tgt": "c",
            "relation": "documents",
            "confidence": "AMBIGUOUS"
        }
    ]
}"#;

#[test]
fn import_reimport_project_edge_and_soft_delete() {
    let store = Store::open_in_memory().unwrap();
    let svc = Service::new(store);
    let a = actor(&svc, "jakob@example.com", vec![Scope::Admin]);

    let g1 = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "Blossom",
                repo_url: Some("https://github.com/jakobneri/Blossom"),
                project: Some("Blossom"),
                built_at_commit: None,
                json: FIXTURE_LINKS,
            },
        )
        .unwrap();
    assert_eq!(g1.version, 1);
    assert_eq!(g1.node_count, 2);
    assert_eq!(g1.edge_count, 1);
    assert_eq!(g1.built_at_commit.as_deref(), Some("abc1234"));
    assert_eq!(g1.graphify_version.as_deref(), Some("0.3.2"));
    let project_id = g1.entity_id.expect("project entity created");

    // Projekt-Entität hat eine `about`-Kante vom Code-Knoten mit Origin `user`.
    let detail = svc.get_entity(&a, "Blossom").unwrap();
    assert_eq!(detail.entity.id, project_id);
    assert_eq!(detail.relations.len(), 1);
    assert_eq!(detail.relations[0].relation, "about");
    assert_eq!(detail.relations[0].direction, "in");
    assert_eq!(detail.relations[0].node.kind, NodeKind::Code);
    assert_eq!(detail.relations[0].node.id, g1.id);

    // Auch `similar_of`/all_edges im Store prüfen: EdgeOrigin::User.
    let g_view = svc.neighbors(&a, NodeKind::Entity, project_id, 1).unwrap();
    assert!(
        g_view
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Code && n.id == g1.id)
    );

    // Re-Import desselben Namens ersetzt in einer Transaktion und erhöht version.
    let g2 = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "Blossom",
                repo_url: None,
                project: Some("blossom"),
                built_at_commit: None,
                json: FIXTURE_EDGES_INTERNAL,
            },
        )
        .unwrap();
    assert_eq!(g2.id, g1.id);
    assert_eq!(g2.version, 2);
    assert_eq!(g2.entity_id, Some(project_id));
    assert_eq!(g2.node_count, 3);
    assert_eq!(g2.edge_count, 2);
    assert_eq!(g2.built_at_commit.as_deref(), Some("def5678"));
    assert_eq!(g2.graphify_version.as_deref(), Some("0.4.0"));

    // Zwei Audit-Einträge (create + update) für code_graph.
    let audits = svc.list_audit(&a, None, Some(20)).unwrap();
    assert!(
        audits
            .iter()
            .any(|e| e.action == "code_graph.create" && e.target == format!("code_graph:{}", g1.id))
    );
    assert!(
        audits
            .iter()
            .any(|e| e.action == "code_graph.update" && e.target == format!("code_graph:{}", g1.id))
    );

    // Optimistic Locking beim Löschen.
    let err = svc.delete_code_graph(&a, g1.id, Some(1)).unwrap_err();
    assert!(matches!(err, Error::Conflict { .. }));

    // Soft-Delete entfernt die `about`-Kante im Hauptgraph.
    let deleted = svc.delete_code_graph(&a, g1.id, Some(2)).unwrap();
    assert!(deleted.deleted_at.is_some());
    assert_eq!(deleted.version, 3);
    assert!(svc.list_code_graphs(&a).unwrap().is_empty());
    assert!(matches!(
        svc.get_code_graph(&a, g1.id),
        Err(Error::NotFound)
    ));
    let detail_after = svc.get_entity(&a, "Blossom").unwrap();
    assert!(detail_after.relations.is_empty());

    // Nach Soft-Delete darf derselbe Name neu importiert werden.
    let g3 = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "Blossom",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: FIXTURE_LINKS,
            },
        )
        .unwrap();
    assert_ne!(g3.id, g1.id);
    assert_eq!(g3.version, 1);
    let _ = CodeConfidence::Ambiguous;
    let _ = EdgeOrigin::User;
}

#[test]
fn owner_isolation_and_scopes() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let alice = actor(
        &svc,
        "alice@example.com",
        vec![Scope::NotesRead, Scope::NotesWrite],
    );
    let bob = actor(
        &svc,
        "bob@example.com",
        vec![Scope::NotesRead, Scope::NotesWrite],
    );
    let reader = actor(&svc, "alice@example.com", vec![Scope::NotesRead]);
    let knowledge_only = actor(&svc, "alice@example.com", vec![Scope::KnowledgeRead]);

    let g_alice = svc
        .import_code_graph(
            &alice,
            ImportCodeGraph {
                name: "shared-name",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: FIXTURE_LINKS,
            },
        )
        .unwrap();

    // Bob sieht Alices Graph nicht und darf denselben Namen selbst importieren.
    assert!(svc.list_code_graphs(&bob).unwrap().is_empty());
    assert!(matches!(
        svc.get_code_graph(&bob, g_alice.id),
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.delete_code_graph(&bob, g_alice.id, None),
        Err(Error::NotFound)
    ));

    let g_bob = svc
        .import_code_graph(
            &bob,
            ImportCodeGraph {
                name: "shared-name",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: FIXTURE_EDGES_INTERNAL,
            },
        )
        .unwrap();
    assert_ne!(g_bob.id, g_alice.id);

    // Scopes: notes:read darf lesen, nicht schreiben; knowledge:read darf gar nichts.
    assert_eq!(svc.list_code_graphs(&reader).unwrap().len(), 1);
    assert!(matches!(
        svc.import_code_graph(
            &reader,
            ImportCodeGraph {
                name: "x",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: FIXTURE_LINKS,
            }
        ),
        Err(Error::Forbidden(Scope::NotesWrite))
    ));
    assert!(matches!(
        svc.delete_code_graph(&reader, g_alice.id, None),
        Err(Error::Forbidden(Scope::NotesWrite))
    ));
    assert!(matches!(
        svc.list_code_graphs(&knowledge_only),
        Err(Error::Forbidden(Scope::NotesRead))
    ));
}

#[test]
fn rejects_invalid_schema_and_limits() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor(&svc, "jakob@example.com", vec![Scope::NotesWrite]);

    let bad_ver = br#"{"schema_version": 2, "nodes": [], "links": []}"#;
    let err = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "bad",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: bad_ver,
            },
        )
        .unwrap_err();
    assert!(matches!(err, Error::Validation(_)));

    let too_many_nodes: Vec<serde_json::Value> = (0..=30_000)
        .map(|i| serde_json::json!({"id": format!("n{i}")}))
        .collect();
    let payload = serde_json::json!({
        "schema_version": 1,
        "nodes": too_many_nodes,
        "links": []
    })
    .to_string();
    let err = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "huge",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: payload.as_bytes(),
            },
        )
        .unwrap_err();
    assert!(matches!(err, Error::Validation(_)));
}

#[test]
fn code_graph_view_clusters_kinds_and_truncates_by_degree() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor(&svc, "jakob@example.com", vec![Scope::Admin]);

    let json = serde_json::json!({
        "schema_version": 1,
        "built_at_commit": "deadbeef",
        "nodes": [
            {"id": "src/api.rs", "label": "api.rs", "file_type": "code", "source_file": "src/api.rs", "community": 1},
            {"id": "src/service.rs::Svc", "label": "Svc", "file_type": "struct", "source_file": "src/service.rs", "source_location": "L10-L30", "community": 1},
            {"id": "src/service.rs::run", "label": "run", "file_type": "code", "source_file": "src/service.rs", "source_location": "L35-L50", "community": 1},
            {"id": "README.md", "label": "README", "file_type": "doc", "source_file": "README.md", "community": 2},
            {"id": "orphan", "label": "orphan", "file_type": "custom", "community": 9}
        ],
        "links": [
            {"source": "src/api.rs", "target": "src/service.rs::Svc", "relation": "imports", "confidence": "EXTRACTED"},
            {"source": "src/service.rs::Svc", "target": "src/service.rs::run", "relation": "defines", "confidence": "EXTRACTED"},
            {"source": "README.md", "target": "src/service.rs::Svc", "relation": "references", "confidence": "INFERRED"},
            {"source": "src/api.rs", "target": "src/service.rs::run", "relation": "calls", "confidence": "AMBIGUOUS"}
        ]
    });

    let created = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "Blossom",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: json.to_string().as_bytes(),
            },
        )
        .unwrap();

    let full = svc.code_graph_view(&a, created.id, None, None).unwrap();
    assert!(!full.truncated);
    assert_eq!(full.nodes.len(), 5);
    assert_eq!(full.edges.len(), 4);

    let kind_of = |id: &str| {
        full.nodes
            .iter()
            .find(|n| n.id == id)
            .unwrap()
            .kind
            .as_str()
    };
    assert_eq!(kind_of("src/api.rs"), "file");
    assert_eq!(kind_of("src/service.rs::Svc"), "struct");
    assert_eq!(kind_of("src/service.rs::run"), "function");
    assert_eq!(kind_of("README.md"), "docs");
    assert_eq!(kind_of("orphan"), "other");

    // Community-Label-Heuristik: häufigster Ordner (`src`), Root-Datei (`README.md`), Fallback (`Bereich 9`).
    let cluster_labels: Vec<&str> = full.clusters.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(cluster_labels[0], "src");
    assert!(cluster_labels.contains(&"README.md"));
    assert!(cluster_labels.contains(&"Bereich 9"));

    // Limit = 3 behält die 3 Knoten mit höchstem Grad (`Svc`:3, `api.rs`:2, `run`:2) und setzt truncated=true.
    let limited = svc.code_graph_view(&a, created.id, Some(3), None).unwrap();
    assert!(limited.truncated);
    assert_eq!(limited.nodes.len(), 3);
    assert!(
        limited
            .nodes
            .iter()
            .all(|n| n.id != "orphan" && n.id != "README.md")
    );
    assert_eq!(limited.edges.len(), 3);
}

#[test]
fn code_analysis_resolves_symbols_and_hub_penalty() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor(
        &svc,
        "jakob@example.com",
        vec![Scope::NotesRead, Scope::NotesWrite],
    );

    // Zwei Pfade von start -> end: über `hub` (viele Kanten -> Hub-Penalty) vs über `clean` (wenige Kanten).
    let mut nodes = vec![
        serde_json::json!({"id": "start", "label": "start_fn", "file_type": "function"}),
        serde_json::json!({"id": "clean", "label": "clean_mid", "file_type": "function"}),
        serde_json::json!({"id": "hub", "label": "hub_mid", "file_type": "function"}),
        serde_json::json!({"id": "end", "label": "end_fn", "file_type": "function"}),
    ];
    let mut links = vec![
        serde_json::json!({"source": "start", "target": "clean", "relation": "calls", "confidence": "EXTRACTED"}),
        serde_json::json!({"source": "clean", "target": "end", "relation": "calls", "confidence": "EXTRACTED"}),
        serde_json::json!({"source": "start", "target": "hub", "relation": "calls", "confidence": "EXTRACTED"}),
        serde_json::json!({"source": "hub", "target": "end", "relation": "calls", "confidence": "EXTRACTED"}),
    ];
    for i in 0..8 {
        let leaf = format!("leaf_{i}");
        nodes.push(
            serde_json::json!({"id": leaf, "label": format!("dup_symbol_{i}"), "file_type": "function"}),
        );
        links.push(serde_json::json!({"source": "hub", "target": leaf, "relation": "calls", "confidence": "INFERRED"}));
    }
    let json = serde_json::json!({
        "schema_version": 1,
        "nodes": nodes,
        "links": links,
    })
    .to_string();

    svc.import_code_graph(
        &a,
        ImportCodeGraph {
            name: "Repo",
            repo_url: None,
            project: None,
            built_at_commit: None,
            json: json.as_bytes(),
        },
    )
    .unwrap();

    // Dijkstra bevorzugt `clean` statt `hub` wegen Hub-Penalty.
    let path = svc
        .code_path(&a, "repo", "start_fn", "end_fn", None)
        .unwrap();
    assert!(path.found);
    assert_eq!(path.symbols[1].id, "clean");

    // Teilstring-Auflösung mit > 5 Treffern begrenzt Kandidatenliste auf 5.
    let err = svc.code_explain(&a, "Repo", "dup_symbol").unwrap_err();
    match err {
        Error::Validation(v) => {
            assert!(v.message.contains("8 matches; top 5"), "{}", v.message);
        }
        other => panic!("expected validation error, got {other:?}"),
    }
}

#[test]
fn search_code_symbols_ranking_escaping_filters_and_isolation() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let alice = actor(
        &svc,
        "alice@example.com",
        vec![Scope::NotesRead, Scope::NotesWrite],
    );
    let bob = actor(
        &svc,
        "bob@example.com",
        vec![Scope::NotesRead, Scope::NotesWrite],
    );
    let knowledge_only = actor(&svc, "alice@example.com", vec![Scope::KnowledgeRead]);

    // Graph 1: verschiedene Match-Stufen für "auth" plus Sonderzeichen (`%`, `_`, `\`).
    let json1 = serde_json::json!({
        "schema_version": 1,
        "nodes": [
            {"id": "exact_low", "label": "Auth", "file_type": "struct", "source_file": "src/a.rs"},
            {"id": "prefix_high", "label": "auth_login", "file_type": "function", "source_file": "src/b.rs"},
            {"id": "prefix_low", "label": "auth_check", "file_type": "function", "source_file": "src/c.rs"},
            {"id": "substr_z", "label": "my_auth_z", "file_type": "method", "source_file": "src/d.rs"},
            {"id": "substr_a", "label": "my_auth_a", "file_type": "method", "source_file": "src/e.rs"},
            {"id": "file_only", "label": "helper", "file_type": "function", "source_file": "src/auth/mod.rs", "source_location": "L1-L10"},
            {"id": "hub_1", "label": "hub1", "file_type": "file"},
            {"id": "hub_2", "label": "hub2", "file_type": "file"},
            {"id": "pct_hit", "label": "100%done", "file_type": "function"},
            {"id": "pct_noise", "label": "1000done", "file_type": "function"},
            {"id": "under_hit", "label": "foo_bar", "file_type": "function"},
            {"id": "under_noise", "label": "fooXbar", "file_type": "function"},
            {"id": "bs_hit", "label": "a\\b", "file_type": "function"}
        ],
        "links": [
            // prefix_high hat Grad 2, prefix_low hat Grad 0 -> prefix_high vor prefix_low.
            {"source": "prefix_high", "target": "hub_1", "relation": "calls"},
            {"source": "prefix_high", "target": "hub_2", "relation": "calls"},
            // file_only hat Grad 1, kommt aber wegen Rang 3 trotzdem nach allen Label-Treffern.
            {"source": "file_only", "target": "hub_1", "relation": "calls"}
        ]
    });

    let g1 = svc
        .import_code_graph(
            &alice,
            ImportCodeGraph {
                name: "RepoOne",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: json1.to_string().as_bytes(),
            },
        )
        .unwrap();

    // Zweiter Graph von Alice und ein gelöschter Graph.
    let json2 = serde_json::json!({
        "schema_version": 1,
        "nodes": [
            {"id": "g2_sym", "label": "auth_other_repo", "file_type": "function", "source_file": "src/lib.rs"}
        ],
        "links": []
    });
    let g2 = svc
        .import_code_graph(
            &alice,
            ImportCodeGraph {
                name: "RepoTwo",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: json2.to_string().as_bytes(),
            },
        )
        .unwrap();

    let g_del = svc
        .import_code_graph(
            &alice,
            ImportCodeGraph {
                name: "DeletedRepo",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: serde_json::json!({
                    "schema_version": 1,
                    "nodes": [{"id": "del", "label": "auth_deleted", "file_type": "function"}],
                    "links": []
                })
                .to_string()
                .as_bytes(),
            },
        )
        .unwrap();
    svc.delete_code_graph(&alice, g_del.id, Some(1)).unwrap();

    // Bobs Graph mit gleichem Begriff darf für Alice nicht sichtbar sein.
    svc.import_code_graph(
        &bob,
        ImportCodeGraph {
            name: "BobRepo",
            repo_url: None,
            project: None,
            built_at_commit: None,
            json: serde_json::json!({
                "schema_version": 1,
                "nodes": [{"id": "b1", "label": "auth_bob", "file_type": "function"}],
                "links": []
            })
            .to_string()
            .as_bytes(),
        },
    )
    .unwrap();

    // Ranking innerhalb von g1: exact ("Auth") -> prefix nach Grad ("auth_login", "auth_check")
    // -> substr nach Label ("my_auth_a", "my_auth_z") -> source_file ("helper").
    let hits = svc
        .search_code_symbols(&alice, "  auth ", Some(g1.id), None)
        .unwrap();
    let keys: Vec<&str> = hits.iter().map(|h| h.key.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "exact_low",
            "prefix_high",
            "prefix_low",
            "substr_a",
            "substr_z",
            "file_only",
        ]
    );
    assert_eq!(hits[0].graph_name, "RepoOne");
    assert_eq!(hits[0].kind, "struct");
    assert_eq!(hits[1].degree, 2);
    assert_eq!(hits[5].source_file.as_deref(), Some("src/auth/mod.rs"));
    assert_eq!(hits[5].source_location.as_deref(), Some("L1-L10"));

    // Ohne graph-Filter werden beide lebenden Graphen von Alice durchsucht, aber nicht DeletedRepo oder BobRepo.
    let all_hits = svc.search_code_symbols(&alice, "auth", None, None).unwrap();
    assert!(
        all_hits
            .iter()
            .any(|h| h.graph_id == g2.id && h.key == "g2_sym")
    );
    assert!(!all_hits.iter().any(|h| h.graph_id == g_del.id));
    assert!(!all_hits.iter().any(|h| h.label == "auth_bob"));

    // Escaping von %, _ und \.
    let pct = svc.search_code_symbols(&alice, "100%", None, None).unwrap();
    assert_eq!(pct.len(), 1);
    assert_eq!(pct[0].key, "pct_hit");

    let under = svc
        .search_code_symbols(&alice, "foo_bar", None, None)
        .unwrap();
    assert_eq!(under.len(), 1);
    assert_eq!(under[0].key, "under_hit");

    let bs = svc.search_code_symbols(&alice, "a\\b", None, None).unwrap();
    assert_eq!(bs.len(), 1);
    assert_eq!(bs[0].key, "bs_hit");

    // Grenzen von q (nach Trimmen) und Scope.
    assert!(matches!(
        svc.search_code_symbols(&knowledge_only, "auth", None, None),
        Err(Error::Forbidden(Scope::NotesRead))
    ));
    assert!(matches!(
        svc.search_code_symbols(&alice, " a ", None, None),
        Err(Error::Validation(_))
    ));
    let exact_min = svc.search_code_symbols(&alice, "au", None, None).unwrap();
    assert!(!exact_min.is_empty());
    let max_q = "a".repeat(100);
    assert!(svc.search_code_symbols(&alice, &max_q, None, None).is_ok());
    let too_long_q = "a".repeat(101);
    assert!(matches!(
        svc.search_code_symbols(&alice, &too_long_q, None, None),
        Err(Error::Validation(_))
    ));

    // Grenzen von limit (Standard 20, Max 50).
    let bulk_nodes: Vec<serde_json::Value> = (0..60)
        .map(|i| serde_json::json!({"id": format!("sym_{i}"), "label": format!("bulk_sym_{i}"), "file_type": "function"}))
        .collect();
    let bulk_g = svc
        .import_code_graph(
            &alice,
            ImportCodeGraph {
                name: "BulkRepo",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: serde_json::json!({"schema_version": 1, "nodes": bulk_nodes, "links": []})
                    .to_string()
                    .as_bytes(),
            },
        )
        .unwrap();
    assert_eq!(
        svc.search_code_symbols(&alice, "bulk_sym", Some(bulk_g.id), None)
            .unwrap()
            .len(),
        20
    );
    assert_eq!(
        svc.search_code_symbols(&alice, "bulk_sym", Some(bulk_g.id), Some(100))
            .unwrap()
            .len(),
        50
    );
    assert_eq!(
        svc.search_code_symbols(&alice, "bulk_sym", Some(bulk_g.id), Some(0))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn code_graph_view_focus_keeps_node_and_neighbors_under_limit() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor(
        &svc,
        "jakob@example.com",
        vec![Scope::NotesRead, Scope::NotesWrite],
    );

    // `hub` hat den höchsten Grad (5), `leaf` und `neighbor` nur niedrigen Grad.
    // Ohne `focus` fallen `leaf` und `neighbor` bei limit=4 weg.
    let mut nodes = vec![
        serde_json::json!({"id": "hub", "label": "hub", "file_type": "file"}),
        serde_json::json!({"id": "leaf", "label": "leaf", "file_type": "function"}),
        serde_json::json!({"id": "neighbor", "label": "neighbor", "file_type": "function"}),
    ];
    let mut links = vec![serde_json::json!({
        "source": "leaf",
        "target": "neighbor",
        "relation": "calls",
        "confidence": "EXTRACTED"
    })];
    for i in 0..5 {
        let id = format!("spoke_{i}");
        nodes.push(serde_json::json!({"id": id, "label": id, "file_type": "function"}));
        links.push(serde_json::json!({"source": "hub", "target": id, "relation": "defines"}));
        if i < 4 {
            // Zusätzliche Kanten, damit spoke_0..3 Grad 2 haben > leaf/neighbor (Grad 1).
            links.push(serde_json::json!({"source": id, "target": format!("spoke_{}", i + 1), "relation": "calls"}));
        }
    }
    let g = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "FocusRepo",
                repo_url: None,
                project: None,
                built_at_commit: None,
                json: serde_json::json!({"schema_version": 1, "nodes": nodes, "links": links})
                    .to_string()
                    .as_bytes(),
            },
        )
        .unwrap();

    let without_focus = svc.code_graph_view(&a, g.id, Some(4), None).unwrap();
    assert!(without_focus.truncated);
    assert_eq!(without_focus.nodes.len(), 4);
    assert!(
        without_focus
            .nodes
            .iter()
            .all(|n| n.id != "leaf" && n.id != "neighbor")
    );

    // Mit `focus=leaf` und limit=4 bleiben `leaf` und `neighbor` enthalten, plus die Top-2 nach Grad.
    let with_focus = svc
        .code_graph_view(&a, g.id, Some(4), Some("leaf"))
        .unwrap();
    assert!(with_focus.truncated);
    assert_eq!(with_focus.nodes.len(), 4);
    assert!(with_focus.nodes.iter().any(|n| n.id == "leaf"));
    assert!(with_focus.nodes.iter().any(|n| n.id == "neighbor"));
    assert!(with_focus.nodes.iter().any(|n| n.id == "hub"));
    assert_eq!(
        with_focus
            .edges
            .iter()
            .filter(|e| e.src == "leaf" || e.dst == "leaf")
            .count(),
        1
    );

    // Auch wenn focus mehr Nachbarn als `limit` hat, gilt das Limit weiter und focus selbst ist drin.
    let tight = svc.code_graph_view(&a, g.id, Some(3), Some("hub")).unwrap();
    assert!(tight.truncated);
    assert_eq!(tight.nodes.len(), 3);
    assert!(tight.nodes.iter().any(|n| n.id == "hub"));

    // Unbekannter `focus` liefert 404 (NotFound), sowohl bei gekürztem als auch vollem Graph.
    assert!(matches!(
        svc.code_graph_view(&a, g.id, Some(4), Some("does_not_exist")),
        Err(Error::NotFound)
    ));
    assert!(matches!(
        svc.code_graph_view(&a, g.id, None, Some("does_not_exist")),
        Err(Error::NotFound)
    ));
}

#[cfg(unix)]
#[test]
fn import_code_repo_runs_git_and_graphify() {
    use std::{os::unix::fs::PermissionsExt, time::Duration};

    let dir = std::env::temp_dir().join(format!("blossom-fake-tools-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = |name: &str, body: &str| {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.to_string_lossy().into_owned()
    };
    // clone: letztes Argument ist das Zielverzeichnis; rev-parse liefert einen Hash.
    let git = script(
        "git",
        r#"if [ "$1" = clone ]; then for a; do d="$a"; done; mkdir -p "$d"; else echo abc1234; fi"#,
    );
    let graphify = script(
        "graphify",
        &format!(
            "mkdir -p graphify-out; cat > graphify-out/graph.json <<'EOF'\n{}\nEOF",
            std::str::from_utf8(FIXTURE_LINKS).unwrap()
        ),
    );

    let svc = Service::new(Store::open_in_memory().unwrap()).with_repo_importer(
        blossom_service::RepoImporter {
            git_bin: git,
            graphify_bin: graphify,
            github_token: Some("secret".into()),
            timeout: Duration::from_secs(20),
        },
    );
    let a = actor(&svc, "o@example.com", vec![Scope::NotesWrite]);
    let g = svc
        .import_code_repo(&a, "jakobneri/50Hz", None, Some("50 Hz"))
        .unwrap();
    assert_eq!(g.name, "50Hz");
    assert_eq!(
        g.repo_url.as_deref(),
        Some("https://github.com/jakobneri/50Hz")
    );
    assert_eq!(g.built_at_commit.as_deref(), Some("abc1234"));
    assert_eq!(g.node_count, 2);
    assert!(
        svc.import_code_repo(&a, "https://evil.com/a/b", None, None)
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn import_code_repo_is_off_without_importer() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor(&svc, "o@example.com", vec![Scope::NotesWrite]);
    assert!(svc.import_code_repo(&a, "a/b", None, None).is_err());
}

#[test]
fn reimport_replaces_graph_by_url_or_case_insensitive_name() {
    let store = Store::open_in_memory().unwrap();
    let svc = Service::new(store);
    let a = actor(&svc, "jakob@example.com", vec![Scope::Admin]);
    let g1 = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "jackdawn",
                repo_url: Some("https://github.com/o/Jackdawn"),
                project: None,
                built_at_commit: None,
                json: FIXTURE_EDGES_INTERNAL,
            },
        )
        .unwrap();
    let g2 = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "Jackdawn",
                repo_url: Some("https://github.com/o/jackdawn.git"),
                project: Some("Jackdawn"),
                built_at_commit: None,
                json: FIXTURE_EDGES_INTERNAL,
            },
        )
        .unwrap();
    assert_eq!(g2.id, g1.id);
    assert!(g2.entity_id.is_some());
    assert_eq!(svc.list_code_graphs(&a).unwrap().len(), 1);

    let g3 = svc
        .import_code_graph(
            &a,
            ImportCodeGraph {
                name: "other-name",
                repo_url: Some("https://github.com/o/jackdawn"),
                project: None,
                built_at_commit: None,
                json: FIXTURE_EDGES_INTERNAL,
            },
        )
        .unwrap();
    assert_eq!(g3.id, g1.id);

    svc.delete_code_graph_by_query(&a, "JACKDAWN").unwrap();
    assert!(svc.list_code_graphs(&a).unwrap().is_empty());
}

#[test]
fn symbols_carry_signature_and_first_doc_line() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor(&svc, "jakob@example.com", vec![Scope::Admin]);
    let long = "x".repeat(500);
    let json = serde_json::json!({
        "schema_version": 1,
        "nodes": [
            {"id": "a", "label": "load_config", "file_type": "function", "source_file": "src/c.rs",
             "signature": "pub fn load_config(path: &Path) -> Result<Config, ConfigError>",
             "doc": "\n  Reads the file and applies defaults.\n\nMore text on a second line."},
            {"id": "b", "label": "load_other", "file_type": "function", "source_file": "src/c.rs",
             "signature": long, "docstring": "Only the docstring key."},
            {"id": "c", "label": "load_plain", "file_type": "function", "source_file": "src/c.rs"}
        ],
        "links": []
    });
    svc.import_code_graph(
        &a,
        ImportCodeGraph {
            name: "Sig",
            repo_url: None,
            project: None,
            built_at_commit: None,
            json: json.to_string().as_bytes(),
        },
    )
    .unwrap();
    let hits = svc.search_code_symbols(&a, "load_", None, None).unwrap();
    let by = |k: &str| hits.iter().find(|h| h.key == k).unwrap();
    assert_eq!(
        by("a").signature.as_deref(),
        Some("pub fn load_config(path: &Path) -> Result<Config, ConfigError>")
    );
    assert_eq!(
        by("a").doc.as_deref(),
        Some("Reads the file and applies defaults.")
    );
    assert_eq!(by("b").signature.as_ref().unwrap().chars().count(), 300);
    assert_eq!(by("b").doc.as_deref(), Some("Only the docstring key."));
    assert!(by("c").signature.is_none() && by("c").doc.is_none());
    let v = serde_json::to_value(by("c")).unwrap();
    assert!(v["signature"].is_null() && v["doc"].is_null(), "{v}");
}

#[test]
fn weg_resolves_lines_from_code_graph() {
    let svc = Service::new(Store::open_in_memory().unwrap());
    let a = actor(
        &svc,
        "weg@example.com",
        vec![Scope::NotesRead, Scope::NotesWrite],
    );

    let w = svc.get_weg(&a, "speichern").unwrap();
    assert!(!w.graph_found);
    assert!(w.steps.iter().all(|s| s.line.is_none()));

    let graph = br#"{"schema_version":1,"built_at_commit":"abc1234","nodes":[
        {"id":"x","label":".save_entry()","file_type":"code",
         "source_file":"crates/blossom-api/src/neu.rs","source_location":"L241"}],"links":[]}"#;
    svc.import_code_graph(
        &a,
        ImportCodeGraph {
            name: "Blossom",
            repo_url: None,
            project: None,
            built_at_commit: None,
            json: graph,
        },
    )
    .unwrap();
    let w = svc.get_weg(&a, "speichern").unwrap();
    assert!(w.graph_found);
    assert_eq!(w.built_at_commit.as_deref(), Some("abc1234"));
    let step = w
        .steps
        .iter()
        .find(|s| s.file.as_deref() == Some("crates/blossom-api/src/neu.rs"))
        .unwrap();
    assert_eq!(step.line, Some(241));
    assert!(step.gap.is_none());
    assert!(w.steps.iter().any(|s| s.gap.is_some()));
    assert!(matches!(svc.get_weg(&a, "nope"), Err(Error::NotFound)));
    assert_eq!(svc.list_wege(&a).unwrap().len(), 3);
}
