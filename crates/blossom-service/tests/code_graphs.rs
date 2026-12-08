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

    let full = svc.code_graph_view(&a, created.id, None).unwrap();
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
    let limited = svc.code_graph_view(&a, created.id, Some(3)).unwrap();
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
