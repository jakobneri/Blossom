//! Sichtbarkeit je Feld für Agenten (S1b, `docs/neu/vertrag.md`). Unsichtbare Felder gibt
//! es für einen Agenten nicht: Einträge, Themen und alles, was daran hängt, fehlen in
//! Listen, Suche und Zahlen, und ein Zugriff darauf antwortet 404, nie 403.

use std::collections::HashSet;

use blossom_domain::{Actor, Id, NodeKind};
use blossom_store::{Repo, Visible};

use crate::{Error, Result, Service, server_config::is_user};

/// Einträge und Themen, die ein eingeschränkter Agent nicht sieht.
#[derive(Debug, Default)]
pub(crate) struct Hidden {
    entries: HashSet<(String, Id)>,
    topics: HashSet<Id>,
}

impl Hidden {
    pub(crate) fn entry(&self, kind: &str, id: Id) -> bool {
        self.entries.contains(&(kind.to_owned(), id))
    }

    /// Alle verborgenen Einträge (Art, ID).
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, Id)> {
        self.entries.iter().map(|(k, id)| (k.as_str(), *id))
    }

    pub(crate) fn topic(&self, id: Id) -> bool {
        self.topics.contains(&id)
    }

    /// Für einen Knoten des Graphen: Notiz, Wissen oder Thema (Entität).
    pub(crate) fn node(&self, kind: NodeKind, id: Id) -> bool {
        match kind {
            NodeKind::Note | NodeKind::Knowledge => self.entry(kind.as_str(), id),
            NodeKind::Entity => self.topic(id),
            _ => false,
        }
    }
}

/// Ob die Rechte des Aufrufers in seinem Workspace etwas verbergen.
pub(crate) fn restricted(actor: &Actor) -> bool {
    if is_user(actor) {
        return false;
    }
    let ws = actor.workspace_id().to_string();
    actor.rights.fields.contains_key(&ws) || !actor.rights.unassigned
}

/// Die erlaubten Felder für die Abfrage; `known` sind alle Felder der Einstellungen.
pub(crate) fn visible_for(actor: &Actor, known: &[String]) -> Option<Visible> {
    if !restricted(actor) {
        return None;
    }
    let ws = actor.workspace_id().to_string();
    let fields = match actor.rights.fields.get(&ws) {
        Some(list) => list.clone(),
        None => known.to_vec(),
    };
    Some(Visible {
        fields,
        unassigned: actor.rights.unassigned,
    })
}

impl Service {
    /// Die verborgenen Einträge und Themen, `None` für Nutzer und offene Agenten.
    pub(crate) fn hidden(&self, actor: &Actor) -> Result<Option<Hidden>> {
        if !restricted(actor) {
            return Ok(None);
        }
        let known = self.known_fields(actor)?;
        let Some(v) = visible_for(actor, &known) else {
            return Ok(None);
        };
        self.store.read(|repo| hidden_in(repo, actor, &known, &v))
    }
}

fn hidden_in(
    repo: &Repo<'_>,
    actor: &Actor,
    known: &[String],
    v: &Visible,
) -> Result<Option<Hidden>> {
    let (entries, topics) =
        repo.hidden_for(actor.workspace_id(), &v.fields, known, v.unassigned)?;
    Ok(Some(Hidden {
        entries: entries.into_iter().collect(),
        topics: topics.into_iter().collect(),
    }))
}

/// Ob ein Agent ein Feld sehen darf (Nutzer und offene Agenten: jedes bekannte).
pub(crate) fn field_visible(actor: &Actor, known: &[String], field: &str) -> bool {
    match visible_for(actor, known) {
        None => true,
        Some(v) => known.iter().any(|k| k == field) && v.fields.iter().any(|f| f == field),
    }
}

/// 404, wenn das Feld für den Agenten unsichtbar ist.
pub(crate) fn ensure_field(actor: &Actor, known: &[String], field: &str) -> Result<()> {
    if field_visible(actor, known, field) {
        Ok(())
    } else {
        Err(Error::NotFound)
    }
}

/// 404, wenn das Thema in einem unsichtbaren Feld liegt.
pub(crate) fn ensure_topic_visible(
    repo: &Repo<'_>,
    actor: &Actor,
    known: &[String],
    topic: Id,
) -> Result<()> {
    if visible_for(actor, known).is_none() {
        return Ok(());
    }
    match repo.topic_field_of(actor.workspace_id(), topic)? {
        Some(f) => ensure_field(actor, known, &f),
        None => Ok(()),
    }
}

/// 404 für einen unsichtbaren Eintrag.
pub(crate) fn ensure_visible(hidden: &Option<Hidden>, kind: &str, id: Id) -> Result<()> {
    if hidden.as_ref().is_some_and(|h| h.entry(kind, id)) {
        Err(Error::NotFound)
    } else {
        Ok(())
    }
}
