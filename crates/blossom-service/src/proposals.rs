//! Vorschläge von Agenten, Einträge zwischen Workspaces zu übertragen (Business F7, Spec §8).
//!
//! Ein Agent darf nie selbst von Persönlich ins Team (oder umgekehrt) übertragen. Er legt einen
//! Vorschlag an, der Nutzer übernimmt oder lehnt ab. Erst beim Übernehmen läuft `share_entry`,
//! als Nutzer und mit Herkunft.

use blossom_domain::{Actor, Id, Scope, now};
use blossom_store::ProposalRow;
use serde::Serialize;

use crate::{
    Error, Result, Service, require,
    server_config::is_user,
    share::{ShareKind, ShareMode},
};

const MAX_OPEN: usize = 50;
const MAX_TITLE: usize = 120;
const MAX_EXCERPT: usize = 400;

/// Ein offener Vorschlag, wie ihn der Nutzer sieht. Der Titel ist Inhalt eines Agenten: nur anzeigen.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ShareProposal {
    #[schema(value_type = String)]
    pub id: Id,
    pub agent: String,
    #[schema(value_type = String)]
    pub from_workspace: Id,
    pub from_name: String,
    #[schema(value_type = String)]
    pub to_workspace: Id,
    pub to_name: String,
    pub kind: ShareKind,
    #[schema(value_type = String)]
    pub entry_id: Id,
    pub mode: ShareMode,
    pub title: String,
    /// Anfang des Inhalts zum Zeitpunkt des Vorschlags (Inhalt eines Agenten: nur anzeigen).
    pub excerpt: String,
    #[schema(value_type = i64)]
    pub created_at: i64,
}

fn kind_of(s: &str) -> Option<ShareKind> {
    match s {
        "note" => Some(ShareKind::Note),
        "knowledge" => Some(ShareKind::Knowledge),
        _ => None,
    }
}

fn mode_of(s: &str) -> Option<ShareMode> {
    match s {
        "copy" => Some(ShareMode::Copy),
        "move" => Some(ShareMode::Move),
        _ => None,
    }
}

fn view(r: ProposalRow) -> Option<ShareProposal> {
    Some(ShareProposal {
        id: r.id,
        agent: r.agent_name,
        from_workspace: r.src_workspace,
        from_name: r.src_name,
        to_workspace: r.dst_workspace,
        to_name: r.dst_name,
        kind: kind_of(&r.kind)?,
        entry_id: r.entry_id,
        mode: mode_of(&r.mode)?,
        title: r.title,
        excerpt: r.excerpt,
        created_at: r.created_at,
    })
}

impl Service {
    /// Ein Agent schlägt vor, einen Eintrag von `from` (leer = Persönlich) nach `to` zu übertragen.
    /// Beide Workspaces müssen für die Verbindung freigegeben sein, der Eintrag lesbar.
    pub fn propose_share(
        &self,
        actor: &Actor,
        from: Option<&str>,
        to: &str,
        kind: ShareKind,
        id: Id,
        mode: ShareMode,
    ) -> Result<ShareProposal> {
        let src = self.scoped_actor(actor, from)?;
        let dst = self.scoped_actor(actor, Some(to))?;
        if src.owner_id == dst.owner_id {
            return Err(Error::conflict(
                "source and target are the same workspace",
                None,
            ));
        }
        // Wer nichts schreiben darf, schlägt auch nichts vor (Recht „speichern“ der Verbindung).
        require(
            &src,
            match kind {
                ShareKind::Note => Scope::NotesWrite,
                ShareKind::Knowledge => Scope::KnowledgeWrite,
            },
        )?;
        let (title, text, version) = self.proposal_entry(&src, kind, id)?;
        let title: String = title.chars().take(MAX_TITLE).collect();
        let excerpt: String = text.chars().take(MAX_EXCERPT).collect();
        let user = actor.owner_id;
        self.store.write(|repo| {
            let kind_s = match kind {
                ShareKind::Note => "note",
                ShareKind::Knowledge => "knowledge",
            };
            if repo.has_open_proposal(user, src.owner_id, dst.owner_id, kind_s, id)? {
                return Err(Error::conflict("there is already an open proposal", None));
            }
            if repo.open_proposals(user)?.len() >= MAX_OPEN {
                return Err(Error::conflict("too many open proposals", None));
            }
            let name = |ws: Id| -> Result<String> {
                Ok(repo
                    .workspace_by_id(ws)?
                    .map(|w| w.name)
                    .unwrap_or_default())
            };
            let agent_name = match actor.client_id {
                Some(c) => repo
                    .get_client(user, c)?
                    .map(|c| c.name)
                    .unwrap_or_default(),
                None => String::new(),
            };
            let row = ProposalRow {
                id: Id::new(),
                user_id: user,
                client_id: actor.client_id,
                agent_name,
                src_workspace: src.owner_id,
                src_name: name(src.owner_id)?,
                dst_workspace: dst.owner_id,
                dst_name: name(dst.owner_id)?,
                kind: match kind {
                    ShareKind::Note => "note",
                    ShareKind::Knowledge => "knowledge",
                }
                .into(),
                entry_id: id,
                mode: match mode {
                    ShareMode::Copy => "copy",
                    ShareMode::Move => "move",
                }
                .into(),
                title,
                excerpt,
                entry_version: version,
                status: "open".into(),
                created_at: now(),
            };
            repo.insert_proposal(&row)?;
            repo.insert_audit(
                src.owner_id,
                actor.client_id,
                "share.propose",
                &format!("{}:{id}:to:{}", row.kind, dst.owner_id),
                row.created_at,
            )?;
            view(row).ok_or_else(|| Error::internal("invalid proposal"))
        })
    }

    /// Offene Vorschläge an den Nutzer, neueste zuerst. Nur der Nutzer.
    pub fn list_share_proposals(&self, actor: &Actor) -> Result<Vec<ShareProposal>> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let rows = self
            .store
            .read(|repo| repo.open_proposals(actor.owner_id))?;
        Ok(rows.into_iter().filter_map(view).collect())
    }

    /// Übernimmt (überträgt als Nutzer) oder lehnt einen Vorschlag ab. Nur der Nutzer.
    pub fn decide_share_proposal(&self, actor: &Actor, id: Id, accept: bool) -> Result<()> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let p = self
            .store
            .read(|repo| repo.proposal(actor.owner_id, id))?
            .ok_or(Error::NotFound)?;
        if p.status != "open" {
            return Err(Error::conflict("proposal already decided", None));
        }
        let status = if accept { "accepted" } else { "rejected" };
        // Atomar entscheiden: ein zweiter Aufruf scheitert, es entsteht nie eine zweite Kopie.
        let claimed = self
            .store
            .write(|repo| Ok::<_, Error>(repo.claim_proposal(id, status, now())?))?;
        if !claimed {
            return Err(Error::conflict("proposal already decided", None));
        }
        if accept && let Err(e) = self.transfer_proposal(actor, &p) {
            self.store
                .write(|repo| Ok::<_, Error>(repo.reopen_proposal(id)?))?;
            return Err(e);
        }
        Ok(())
    }

    /// Titel, Text und Version des Eintrags im Quell-Workspace; gelöschte gelten als nicht gefunden.
    fn proposal_entry(
        &self,
        src: &Actor,
        kind: ShareKind,
        id: Id,
    ) -> Result<(String, String, i64)> {
        match kind {
            ShareKind::Note => {
                let n = self.get_note(src, id)?;
                if n.deleted_at.is_some() {
                    return Err(Error::NotFound);
                }
                Ok((n.title, n.body_md, n.version))
            }
            ShareKind::Knowledge => {
                let k = self.get_knowledge(src, id)?.knowledge;
                if k.deleted_at.is_some() {
                    return Err(Error::NotFound);
                }
                let title = k.content.lines().next().unwrap_or_default().to_owned();
                Ok((title, k.content, k.version))
            }
        }
    }

    fn transfer_proposal(&self, actor: &Actor, p: &ProposalRow) -> Result<()> {
        let (kind, mode) = match (kind_of(&p.kind), mode_of(&p.mode)) {
            (Some(k), Some(m)) => (k, m),
            _ => return Err(Error::internal("invalid proposal")),
        };
        // Der Nutzer hat den Stand beim Vorschlag gesehen; hat sich der Eintrag seither
        // geändert, geht nichts rüber.
        let src = self.scoped_actor(actor, Some(&p.src_workspace.to_string()))?;
        let (_, _, version) = self.proposal_entry(&src, kind, p.entry_id)?;
        if version != p.entry_version {
            return Err(Error::conflict(
                "the entry changed since the proposal was made",
                None,
            ));
        }
        self.share_entry(
            actor,
            &p.src_workspace.to_string(),
            &p.dst_workspace.to_string(),
            kind,
            p.entry_id,
            mode,
        )?;
        Ok(())
    }
}
