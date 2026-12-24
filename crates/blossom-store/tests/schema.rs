use blossom_store::{SCHEMA_VERSION, Store, StoreError};
use rusqlite::{Connection, params};

const TABLES: &[&str] = &[
    "user",
    "client",
    "note",
    "folder",
    "knowledge",
    "chunk",
    "chunk_fts",
    "entity",
    "edge",
    "tag",
    "note_tag",
    "oauth_client",
    "oauth_code",
    "oauth_token",
    "revision",
    "audit",
    "import_job",
    "import_map",
    "code_graph",
    "code_node",
    "code_edge",
    "workspace",
    "membership",
    "identity",
    "topic_field",
    "entry_placement",
    "entry_read",
    "neu_meta",
    "placement_rule",
];

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("blossom-store-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("blossom.db")
}

#[test]
fn fresh_database_is_migrated_and_reopen_is_idempotent() {
    let path = temp_db("reopen");
    {
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        store.ping().unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);

    let conn = Connection::open(&path).unwrap();
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    for table in TABLES {
        let n: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "table {table} missing");
    }
}

#[test]
fn newer_schema_is_refused() {
    let path = temp_db("too-new");
    drop(Store::open(&path).unwrap());
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    assert!(matches!(
        Store::open(&path),
        Err(StoreError::SchemaTooNew { .. })
    ));
}

#[test]
fn constraints_and_fts_work() {
    let path = temp_db("constraints");
    drop(Store::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();

    let user = [1u8; 16];
    conn.execute(
        "INSERT INTO user (id, email, created_at) VALUES (?1, 'a@example.com', 0)",
        [&user[..]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO workspace (id, kind, name, slug, owner_user_id, created_at)
         VALUES (?1, 'personal', 'a', 'a', ?1, 0)",
        [&user[..]],
    )
    .unwrap();

    let insert_note = |id: u8, path: &str, deleted: Option<i64>| {
        conn.execute(
            "INSERT INTO note (id, owner_id, path, title, source, created_at, updated_at, deleted_at)
             VALUES (?1, ?2, ?3, 't', 'web', 0, 0, ?4)",
            params![&[id; 16][..], &user[..], path, deleted],
        )
    };
    insert_note(10, "Inbox/a.md", None).unwrap();
    // Gleicher Pfad für eine zweite lebende Notiz: verboten.
    assert!(insert_note(11, "Inbox/a.md", None).is_err());
    // Für eine gelöschte Notiz erlaubt.
    insert_note(12, "Inbox/a.md", Some(1)).unwrap();
    // Unbekannte Quelle: CHECK greift.
    assert!(
        conn.execute(
            "INSERT INTO note (id, owner_id, path, title, source, created_at, updated_at)
             VALUES (?1, ?2, 'x.md', 't', 'fax', 0, 0)",
            params![&[13u8; 16][..], &user[..]],
        )
        .is_err()
    );
    // Fremdschlüssel auf user greift.
    assert!(insert_note(14, "y.md", None).is_ok());
    assert!(
        conn.execute(
            "INSERT INTO folder (id, owner_id, path, created_at) VALUES (?1, ?2, 'Leer', 0)",
            params![&[15u8; 16][..], &[9u8; 16][..]],
        )
        .is_err()
    );

    // FTS5 bleibt per Trigger synchron, inkl. Umlaut-Normalisierung.
    conn.execute(
        "INSERT INTO chunk (owner_id, owner_kind, owner_ref, idx, text, content_hash)
         VALUES (?1, 'note', ?2, 0, 'Kirschblüten im Frühling', x'00')",
        params![&user[..], &[10u8; 16][..]],
    )
    .unwrap();
    let hits = |q: &str| -> i64 {
        conn.query_row(
            "SELECT count(*) FROM chunk_fts WHERE chunk_fts MATCH ?1",
            [q],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(hits("fruhling"), 1);
    conn.execute("UPDATE chunk SET text = 'Herbstlaub'", [])
        .unwrap();
    assert_eq!(hits("fruhling"), 0);
    assert_eq!(hits("herbstlaub"), 1);
    conn.execute("DELETE FROM chunk", []).unwrap();
    assert_eq!(hits("herbstlaub"), 0);

    // Code-Graph-Tabellen sowie `edge` ('code') und `revision` ('code_graph') prüfen.
    let graph_id = [20u8; 16];
    let entity_id = [21u8; 16];
    conn.execute(
        "INSERT INTO entity (id, owner_id, name, norm_name, type, created_at, updated_at)
         VALUES (?1, ?2, 'Blossom', 'blossom', 'project', 0, 0)",
        params![&entity_id[..], &user[..]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO code_graph (id, owner_id, name, entity_id, created_at, updated_at)
         VALUES (?1, ?2, 'Blossom', ?3, 0, 0)",
        params![&graph_id[..], &user[..], &entity_id[..]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO edge (id, owner_id, src_kind, src_id, dst_kind, dst_id, relation, origin, created_at)
         VALUES (?1, ?2, 'code', ?3, 'entity', ?4, 'about', 'user', 0)",
        params![&[22u8; 16][..], &user[..], &graph_id[..], &entity_id[..]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO revision (id, owner_id, entity_kind, entity_id, version, snapshot, ts)
         VALUES (?1, ?2, 'code_graph', ?3, 1, '{}', 0)",
        params![&[23u8; 16][..], &user[..], &graph_id[..]],
    )
    .unwrap();
}

#[test]
fn snapshot_is_a_valid_database() {
    let path = temp_db("snapshot");
    let store = Store::open(&path).unwrap();
    let dest = path.with_file_name("snap.db");
    store.snapshot(&dest).unwrap();
    assert!(store.snapshot(&dest).is_err(), "must not overwrite");
    // Ohne Migration prüfbar, auch mit sqlite-vec-Tabelle (kein sqlite3 auf dem Host nötig).
    Store::verify_file(&dest).unwrap();
    let copy = Store::open(&dest).unwrap();
    assert_eq!(copy.schema_version().unwrap(), SCHEMA_VERSION);
}

#[test]
fn verify_file_rejects_damaged_and_foreign_files() {
    let path = temp_db("verify-bad");
    let store = Store::open(&path).unwrap();
    let dest = path.with_file_name("verify-snap.db");
    store.snapshot(&dest).unwrap();
    let mut bytes = std::fs::read(&dest).unwrap();
    // Zweite Seite zerstören (Seitengröße steht im Kopf).
    let ps = usize::from(u16::from_be_bytes([bytes[16], bytes[17]]));
    for b in &mut bytes[ps..2 * ps] {
        *b = 0xA5;
    }
    let bad = path.with_file_name("verify-bad.db");
    std::fs::write(&bad, bytes).unwrap();
    assert!(Store::verify_file(&bad).is_err());
    let junk = path.with_file_name("verify-junk.db");
    std::fs::write(&junk, b"not a database at all, just some text").unwrap();
    assert!(Store::verify_file(&junk).is_err());
    let empty = path.with_file_name("verify-empty.db");
    drop(
        Connection::open(&empty)
            .unwrap()
            .execute("CREATE TABLE t (x)", []),
    );
    assert!(
        Store::verify_file(&empty).is_err(),
        "valid but schema-less file must fail"
    );
}

#[test]
fn degree_backfill_fills_code_graphs_imported_before_0008() {
    use blossom_domain::{CodeConfidence, CodeEdge, CodeGraph, CodeNode, Id};

    let path = temp_db("degree-backfill");
    let owner = Id::new();
    let graph = Id::new();
    let node = |key: &str| CodeNode {
        key: key.into(),
        label: key.into(),
        kind: "code".into(),
        source_file: None,
        source_location: None,
        community: None,
        signature: None,
        doc: None,
    };
    let edge = |src: &str, dst: &str| CodeEdge {
        src_key: src.into(),
        dst_key: dst.into(),
        relation: "calls".into(),
        confidence: CodeConfidence::Extracted,
    };
    {
        let store = Store::open(&path).unwrap();
        store
            .write(|repo| {
                repo.insert_user(owner, "a@example.com", "admin", 0)?;
                repo.insert_code_graph(
                    owner,
                    &CodeGraph {
                        id: graph,
                        name: "g".into(),
                        repo_url: None,
                        built_at_commit: None,
                        graphify_version: None,
                        entity_id: None,
                        node_count: 3,
                        edge_count: 4,
                        version: 1,
                        created_at: 0,
                        updated_at: 0,
                        deleted_at: None,
                    },
                )?;
                repo.replace_code_graph_contents(
                    owner,
                    graph,
                    &[node("a"), node("b"), node("c")],
                    // Schleife und Kante ins Leere zählen nicht.
                    &[
                        edge("a", "b"),
                        edge("a", "c"),
                        edge("a", "a"),
                        edge("b", "x"),
                    ],
                )?;
                Ok::<_, StoreError>(())
            })
            .unwrap();
    }
    // Zustand direkt nach 0008 nachstellen: Grad 0, Schema-Version 8.
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute("UPDATE code_node SET degree = 0", []).unwrap();
        // Migration 13 läuft beim Nachziehen erneut, daher ihre Tabellen vorher entfernen.
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        conn.execute_batch(
            "DROP TABLE identity; DROP TABLE membership; DROP TABLE workspace;
             ALTER TABLE code_node DROP COLUMN signature; ALTER TABLE code_node DROP COLUMN doc;",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 8).unwrap();
    }
    Store::open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let mut stmt = conn
        .prepare("SELECT key, degree FROM code_node ORDER BY key")
        .unwrap();
    let degrees: Vec<(String, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        degrees,
        vec![("a".into(), 2), ("b".into(), 1), ("c".into(), 1)]
    );
}

#[test]
fn migration_13_backfills_personal_workspaces_and_google_identities() {
    let path = temp_db("workspaces-backfill");
    drop(Store::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    // Zustand vor Migration 13 nachstellen.
    conn.execute_batch(
        "DROP TABLE identity; DROP TABLE membership; DROP TABLE workspace;
             ALTER TABLE code_node DROP COLUMN signature; ALTER TABLE code_node DROP COLUMN doc;",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 12).unwrap();
    let (a, b) = ([1u8; 16], [2u8; 16]);
    for (id, email, sub) in [
        (&a, "a@example.com", Some("sub-a")),
        (&b, "b@example.com", None),
    ] {
        conn.execute(
            "INSERT INTO user (id, google_sub, email, created_at) VALUES (?1, ?2, ?3, 5)",
            params![&id[..], sub, email],
        )
        .unwrap();
    }
    drop(conn);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    drop(store);
    let conn = Connection::open(&path).unwrap();
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(
        count("SELECT count(*) FROM workspace WHERE kind = 'personal' AND id = owner_user_id"),
        2
    );
    assert_eq!(
        count("SELECT count(*) FROM membership WHERE role = 'owner' AND workspace_id = user_id"),
        2
    );
    assert_eq!(
        count("SELECT count(*) FROM identity WHERE provider = 'google' AND subject = 'sub-a'"),
        1
    );
    assert_eq!(count("SELECT count(*) FROM identity"), 1);
}

#[test]
fn content_tables_reference_workspace_and_data_survives_migration_14() {
    let path = temp_db("workspace-fk");
    drop(Store::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    for table in [
        "note",
        "folder",
        "knowledge",
        "entity",
        "edge",
        "revision",
        "audit",
        "code_graph",
    ] {
        let sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_schema WHERE name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            sql.contains("REFERENCES workspace (id)"),
            "{table} still references user"
        );
        assert!(
            !sql.contains("REFERENCES user (id)"),
            "{table} still references user"
        );
    }
    let client_sql: String = conn
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name = 'client'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(client_sql.contains("REFERENCES user (id)"));

    // Ein Team-Workspace (ohne Nutzer-Zeile) darf Inhalte besitzen.
    let team = [9u8; 16];
    conn.execute(
        "INSERT INTO workspace (id, kind, name, slug, created_at) VALUES (?1, 'team', 'T', 't', 0)",
        [&team[..]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO note (id, owner_id, path, title, source, created_at, updated_at)
         VALUES (?1, ?2, 'Inbox/t.md', 't', 'web', 0, 0)",
        params![&[5u8; 16][..], &team[..]],
    )
    .unwrap();
    // Unbekannter Workspace: Fremdschlüssel greift weiter.
    assert!(
        conn.execute(
            "INSERT INTO note (id, owner_id, path, title, source, created_at, updated_at)
             VALUES (?1, ?2, 'Inbox/x.md', 't', 'web', 0, 0)",
            params![&[6u8; 16][..], &[7u8; 16][..]],
        )
        .is_err()
    );
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(check, "ok");
    let violations: i64 = conn
        .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(violations, 0);
}

fn has_table(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .unwrap()
        == 1
}

#[test]
fn databases_at_version_23_and_24_get_both_later_tables() {
    // Version 23: weder remote_instance (24) noch share_proposal (25) existieren.
    let path = temp_db("migrations-23");
    drop(Store::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("DROP TABLE share_proposal; DROP TABLE remote_instance;")
        .unwrap();
    conn.pragma_update(None, "user_version", 23).unwrap();
    drop(conn);
    let store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    drop(store);
    let conn = Connection::open(&path).unwrap();
    assert!(has_table(&conn, "remote_instance") && has_table(&conn, "share_proposal"));
    drop(conn);

    // Version 24: remote_instance ist da und behält seine Zeilen, share_proposal kommt dazu.
    let path = temp_db("migrations-24");
    drop(Store::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("DROP TABLE share_proposal;").unwrap();
    conn.pragma_update(None, "user_version", 24).unwrap();
    let before: i64 = conn
        .query_row("SELECT count(*) FROM remote_instance", [], |r| r.get(0))
        .unwrap();
    drop(conn);
    let store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
    drop(store);
    let conn = Connection::open(&path).unwrap();
    assert!(has_table(&conn, "share_proposal"));
    let after: i64 = conn
        .query_row("SELECT count(*) FROM remote_instance", [], |r| r.get(0))
        .unwrap();
    assert_eq!(before, after);
}

#[test]
fn databases_at_versions_24_25_and_26_catch_up_to_the_current_schema() {
    // Tabellen, die erst nach dem jeweiligen Stand dazukamen (neueste zuerst).
    let added: [(u32, &[&str]); 3] = [
        (27, &["remote_agent_grant"]),
        (26, &["linked_user", "invite_linked"]),
        (25, &["share_proposal"]),
    ];
    for from in [24u32, 25, 26] {
        let path = temp_db(&format!("catch-up-{from}"));
        drop(Store::open(&path).unwrap());
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
            for (version, tables) in added {
                if version > from {
                    for t in tables {
                        conn.execute_batch(&format!("DROP TABLE {t};")).unwrap();
                    }
                }
            }
            conn.pragma_update(None, "user_version", from).unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.schema_version().unwrap(),
            SCHEMA_VERSION,
            "from {from}"
        );
        drop(store);
        let conn = Connection::open(&path).unwrap();
        for (_, tables) in added {
            for t in tables {
                let n: i64 = conn
                    .query_row(
                        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                        [t],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(n, 1, "{t} missing after catching up from {from}");
            }
        }
    }
}
