//! Benchmark für Symbolsuche (ADR 0011):
//! `cargo test -p blossom-store --release --test code_search_bench -- --ignored --nocapture`

use std::time::Instant;

use blossom_domain::{CodeConfidence, CodeEdge, CodeGraph, CodeNode, Id};
use blossom_store::Store;
use rusqlite::{Connection, params};

fn measure_subquery(
    conn: &Connection,
    owner: Id,
    q: &str,
    limit: i64,
) -> (usize, std::time::Duration) {
    let exact = q.to_owned();
    let prefix = format!("{q}%");
    let contains = format!("%{q}%");
    let t = Instant::now();
    let mut stmt = conn
        .prepare(
            "SELECT g.id, n.key,
                    (SELECT count(*) FROM code_edge e
                     WHERE e.graph_id = n.graph_id AND e.owner_id = n.owner_id
                       AND e.src_key != e.dst_key AND e.src_key = n.key)
                    + (SELECT count(*) FROM code_edge e
                       WHERE e.graph_id = n.graph_id AND e.owner_id = n.owner_id
                         AND e.src_key != e.dst_key AND e.dst_key = n.key) AS deg,
                    CASE
                        WHEN n.label LIKE ?2 ESCAPE '\\' THEN 0
                        WHEN n.label LIKE ?3 ESCAPE '\\' THEN 1
                        WHEN n.label LIKE ?4 ESCAPE '\\' THEN 2
                        ELSE 3
                    END AS match_rank
             FROM code_node n
             JOIN code_graph g ON g.id = n.graph_id AND g.owner_id = n.owner_id
             WHERE n.owner_id = ?1
               AND g.owner_id = ?1
               AND g.deleted_at IS NULL
               AND (n.label LIKE ?4 ESCAPE '\\' OR n.source_file LIKE ?4 ESCAPE '\\')
             ORDER BY match_rank ASC, deg DESC, n.label ASC, n.key ASC
             LIMIT ?5",
        )
        .unwrap();
    let count = stmt
        .query_map(
            params![owner.as_bytes().as_slice(), exact, prefix, contains, limit],
            |r| r.get::<_, String>(1),
        )
        .unwrap()
        .count();
    (count, t.elapsed())
}

#[test]
#[ignore = "benchmark, run explicitly"]
fn code_symbol_search_fixture_and_30k() {
    let dir = std::env::temp_dir().join(format!("blossom-code-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("code.db");
    let store = Store::open(&db_path).unwrap();
    let owner = Id::new();

    // 1. Kleines Fixture (20 Knoten, 20 Kanten)
    let small_id = Id::new();
    let small_nodes: Vec<CodeNode> = (0..20)
        .map(|i| CodeNode {
            key: format!("src/mod_{i}.rs::fn_{i}"),
            label: if i == 0 {
                "auth".into()
            } else {
                format!("auth_helper_{i}")
            },
            kind: "function".into(),
            source_file: Some(format!("src/mod_{i}.rs")),
            source_location: Some("L1-L10".into()),
            community: Some(0),
            signature: None,
            doc: None,
        })
        .collect();
    let small_edges: Vec<CodeEdge> = (0..19)
        .map(|i| CodeEdge {
            src_key: small_nodes[0].key.clone(),
            dst_key: small_nodes[i + 1].key.clone(),
            relation: "calls".into(),
            confidence: CodeConfidence::Extracted,
        })
        .collect();

    // 2. Generierter 30.000-Knoten / 100.000-Kanten Graph
    let big_id = Id::new();
    let big_nodes: Vec<CodeNode> = (0..30_000)
        .map(|i| {
            let group = if i % 5 == 0 { "service" } else { "handler" };
            CodeNode {
                key: format!("pkg/m{}/{group}_{i}", i % 100),
                label: format!("{group}_fn_{i}"),
                kind: "function".into(),
                source_file: Some(format!("pkg/m{}/{group}.rs", i % 100)),
                source_location: Some(format!("L{}", (i % 500) + 1)),
                community: Some((i % 50) as i64),
                signature: None,
                doc: None,
            }
        })
        .collect();
    let mut big_edges = Vec::with_capacity(100_000);
    for i in 0..100_000usize {
        let a = i % 30_000;
        let b = (i * 7919 + 17) % 30_000;
        if a != b {
            big_edges.push(CodeEdge {
                src_key: big_nodes[a].key.clone(),
                dst_key: big_nodes[b].key.clone(),
                relation: "calls".into(),
                confidence: CodeConfidence::Extracted,
            });
        }
    }

    store
        .write(|repo| {
            repo.insert_user(owner, "bench@example.com", "admin", 0)?;
            repo.insert_code_graph(
                owner,
                &CodeGraph {
                    id: small_id,
                    name: "Fixture".into(),
                    repo_url: None,
                    built_at_commit: None,
                    graphify_version: None,
                    entity_id: None,
                    node_count: small_nodes.len() as u32,
                    edge_count: small_edges.len() as u32,
                    version: 1,
                    created_at: 0,
                    updated_at: 0,
                    deleted_at: None,
                },
            )?;
            repo.replace_code_graph_contents(owner, small_id, &small_nodes, &small_edges)?;
            Ok::<_, blossom_store::StoreError>(())
        })
        .unwrap();

    // Fixture-Messung
    let t = Instant::now();
    let fix_hits = store
        .read(|repo| repo.search_code_symbols(owner, "auth", Some(small_id), 20))
        .unwrap();
    let fix_col = t.elapsed();
    let conn = Connection::open(&db_path).unwrap();
    let (_, fix_sub) = measure_subquery(&conn, owner, "auth", 20);
    eprintln!(
        "fixture (20 nodes): hits={}, stored_degree={:?}, subquery={:?}",
        fix_hits.len(),
        fix_col,
        fix_sub
    );

    // 30.000-Knoten-Import + Messung
    let t_imp = Instant::now();
    store
        .write(|repo| {
            repo.insert_code_graph(
                owner,
                &CodeGraph {
                    id: big_id,
                    name: "Big30k".into(),
                    repo_url: None,
                    built_at_commit: None,
                    graphify_version: None,
                    entity_id: None,
                    node_count: big_nodes.len() as u32,
                    edge_count: big_edges.len() as u32,
                    version: 1,
                    created_at: 0,
                    updated_at: 0,
                    deleted_at: None,
                },
            )?;
            repo.replace_code_graph_contents(owner, big_id, &big_nodes, &big_edges)?;
            Ok::<_, blossom_store::StoreError>(())
        })
        .unwrap();
    eprintln!("30k import (with degree): {:?}", t_imp.elapsed());

    for term in ["service_fn_1234", "service", "fn"] {
        let mut col_times = Vec::new();
        let mut sub_times = Vec::new();
        for _ in 0..5 {
            let t = Instant::now();
            let hits = store
                .read(|repo| repo.search_code_symbols(owner, term, Some(big_id), 20))
                .unwrap();
            col_times.push((hits.len(), t.elapsed()));
            sub_times.push(measure_subquery(&conn, owner, term, 20));
        }
        col_times.sort_by_key(|x| x.1);
        sub_times.sort_by_key(|x| x.1);
        eprintln!(
            "30k q={term:?}: stored_degree median={:?} (hits={}), subquery median={:?} (hits={})",
            col_times[2].1, col_times[2].0, sub_times[2].1, sub_times[2].0
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
