//! Vorwärts-Migrationen beim Start. Der Stand steht in `PRAGMA user_version`;
//! jede Migration läuft in einer eigenen Transaktion. Migrationen werden nie geändert,
//! nur angehängt.

use rusqlite::Connection;

use crate::{Result, StoreError};

const MIGRATIONS: &[(&str, &str)] = &[
    ("init", include_str!("../migrations/0001_init.sql")),
    (
        "client_oauth_link",
        include_str!("../migrations/0002_client_oauth_link.sql"),
    ),
    (
        "web_session",
        include_str!("../migrations/0003_web_session.sql"),
    ),
    (
        "oauth_server",
        include_str!("../migrations/0004_oauth_server.sql"),
    ),
    (
        "chunk_vec",
        include_str!("../migrations/0005_chunk_vec.sql"),
    ),
    ("metrics", include_str!("../migrations/0006_metrics.sql")),
    (
        "code_graph",
        include_str!("../migrations/0007_code_graph.sql"),
    ),
    (
        "code_node_degree",
        include_str!("../migrations/0008_code_node_degree.sql"),
    ),
    (
        "code_node_degree_backfill",
        include_str!("../migrations/0009_code_node_degree_backfill.sql"),
    ),
    (
        "user_settings",
        include_str!("../migrations/0010_user_settings.sql"),
    ),
    (
        "credentials",
        include_str!("../migrations/0011_credentials.sql"),
    ),
    (
        "import_map",
        include_str!("../migrations/0012_import_map.sql"),
    ),
    (
        "workspaces",
        include_str!("../migrations/0013_workspaces.sql"),
    ),
    (
        "workspace_fk",
        include_str!("../migrations/0014_workspace_fk.sql"),
    ),
    ("felder", include_str!("../migrations/0015_felder.sql")),
    ("regeln", include_str!("../migrations/0016_regeln.sql")),
    ("rechte", include_str!("../migrations/0017_rechte.sql")),
    ("font", include_str!("../migrations/0018_font.sql")),
    (
        "code_signature",
        include_str!("../migrations/0019_code_signature.sql"),
    ),
    ("invite", include_str!("../migrations/0020_invite.sql")),
    (
        "agent_grant",
        include_str!("../migrations/0021_agent_grant.sql"),
    ),
    (
        "share_link",
        include_str!("../migrations/0022_share_link.sql"),
    ),
    ("passkey", include_str!("../migrations/0023_passkey.sql")),
    (
        "remote_instance",
        include_str!("../migrations/0024_remote_instance.sql"),
    ),
    (
        "share_proposal",
        include_str!("../migrations/0025_share_proposal.sql"),
    ),
    (
        "linked_user",
        include_str!("../migrations/0026_linked_user.sql"),
    ),
    (
        "remote_agent_grant",
        include_str!("../migrations/0027_remote_agent_grant.sql"),
    ),
    ("threads", include_str!("../migrations/0028_threads.sql")),
    (
        "wake_hook",
        include_str!("../migrations/0029_wake_hook.sql"),
    ),
    (
        "field_reshape",
        include_str!("../migrations/0030_field_reshape.sql"),
    ),
];

/// Schema-Version, die dieses Binary erwartet.
pub const SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32;

pub(crate) fn user_version(conn: &Connection) -> Result<u32> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

pub(crate) fn run(conn: &mut Connection) -> Result<()> {
    let current = user_version(conn)?;
    if current > SCHEMA_VERSION {
        return Err(StoreError::SchemaTooNew {
            found: current,
            supported: SCHEMA_VERSION,
        });
    }
    for (i, (name, sql)) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let version = i as u32 + 1;
        let fail = |source| StoreError::Migration {
            version,
            name,
            source,
        };
        let tx = conn.transaction().map_err(fail)?;
        tx.execute_batch(sql).map_err(fail)?;
        tx.pragma_update(None, "user_version", version)
            .map_err(fail)?;
        tx.commit().map_err(fail)?;
        tracing::info!(version, name, "applied migration");
    }
    Ok(())
}
