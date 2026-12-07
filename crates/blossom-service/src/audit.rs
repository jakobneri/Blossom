use blossom_domain::{Actor, Id, Scope, Timestamp};
use blossom_store::{EntityKind, Repo};
use serde::Serialize;

use crate::{Result, Service, clamp_limit, require};

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AuditEntry {
    pub seq: i64,
    pub client_id: Option<Id>,
    pub action: String,
    pub target: String,
    pub ts: Timestamp,
}

/// Schreibt Revision (Snapshot nach der Änderung) und Audit in der laufenden Transaktion.
#[allow(clippy::too_many_arguments)] // alles Teile eines Eintrags, ein Struct brächte nichts
pub(crate) fn record<T: Serialize>(
    repo: &Repo<'_>,
    actor: &Actor,
    kind: EntityKind,
    id: Id,
    version: i64,
    snapshot: &T,
    action: &str,
    ts: Timestamp,
) -> Result<()> {
    let json = serde_json::to_string(snapshot).map_err(crate::Error::internal)?;
    repo.insert_revision(
        actor.owner_id,
        kind,
        id,
        version,
        &json,
        actor.client_id,
        ts,
    )?;
    repo.insert_audit(
        actor.owner_id,
        actor.client_id,
        &format!("{}.{action}", kind.as_str()),
        &format!("{}:{id}", kind.as_str()),
        ts,
    )?;
    Ok(())
}

impl Service {
    /// Audit-Log, neueste zuerst. Nur mit `admin`.
    pub fn list_audit(
        &self,
        actor: &Actor,
        before: Option<i64>,
        limit: Option<u32>,
    ) -> Result<Vec<AuditEntry>> {
        require(actor, Scope::Admin)?;
        let rows = self
            .store
            .read(|repo| repo.list_audit(actor.owner_id, before, clamp_limit(limit)))?;
        Ok(rows
            .into_iter()
            .map(|r| AuditEntry {
                seq: r.seq,
                client_id: r.client_id,
                action: r.action,
                target: r.target,
                ts: r.ts,
            })
            .collect())
    }
}
