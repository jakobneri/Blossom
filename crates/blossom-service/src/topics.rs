//! Themen: eine Entität mit einer Zuordnung zu einem Feld (ADR 0026, Punkt 3), und Ziele,
//! in die Einträge sortiert werden.

use blossom_domain::{Actor, Entity, Id, Scope, ValidationError, normalize_entity_name, now};
use blossom_store::{EntityKind, Repo};
use serde::{Deserialize, Serialize};

use crate::{
    EntityCandidate, EntryKind, Error, Result, Service, TopicView, audit, error::check_version,
    rights::ensure_unlocked,
};

const MAX_TOPIC_NAME: usize = 60;

/// Ziel einer Zuordnung, genau eine Form: `{topic}`, `{field, new_topic}` oder `{field}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Target {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_topic: Option<String>,
}

/// Ein aufgelöstes Ziel: Feld und Thema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Resolved {
    pub field: String,
    pub topic: Option<Id>,
}

fn invalid(field: &'static str, msg: impl Into<String>) -> Error {
    Error::Validation(ValidationError::new(field, msg))
}

/// 1 bis 60 Zeichen, keine Steuerzeichen.
pub(crate) fn topic_name(raw: &str) -> Result<String> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > MAX_TOPIC_NAME {
        return Err(invalid("name", format!("1 to {MAX_TOPIC_NAME} characters")));
    }
    Ok(name)
}

/// Legt ein Thema im Feld an. Eine einzige gleichnamige Entität, die noch in keinem Feld
/// liegt, wird dazu genommen, statt eine zweite anzulegen. Ist der Name im Feld vergeben,
/// kommt das vorhandene Thema zurück. Zweiter Wert: wurde etwas angelegt?
pub(crate) fn ensure_topic(
    repo: &Repo<'_>,
    actor: &Actor,
    field: &str,
    name: &str,
) -> Result<(Id, bool)> {
    let ws = actor.workspace_id();
    let name = topic_name(name)?;
    let norm = normalize_entity_name(&name);
    if let Some(id) = repo.topic_by_name_in_field(ws, field, &norm)? {
        return Ok((id, false));
    }
    let ts = now();
    let same = repo.find_entities(ws, &norm)?;
    if let [e] = same.as_slice()
        && repo.topic_field_of(ws, e.id)?.is_none()
    {
        repo.set_topic_field(ws, e.id, field)?;
        repo.insert_audit(
            ws,
            actor.client_id,
            "topic.adopt",
            &format!("entity:{}", e.id),
            ts,
        )?;
        return Ok((e.id, true));
    }
    let id = Id::new();
    let entity = Entity {
        id,
        name: name.clone(),
        entity_type: "topic".into(),
        aliases: Vec::new(),
        summary: None,
        created_at: ts,
        updated_at: ts,
        version: 1,
    };
    repo.insert_entity(ws, &entity, &norm)?;
    repo.set_topic_field(ws, id, field)?;
    audit::record(
        repo,
        actor,
        EntityKind::Entity,
        id,
        1,
        &serde_json::json!({ "id": id, "name": name, "field": field }),
        "create",
        ts,
    )?;
    Ok((id, true))
}

/// Prüft ein Ziel gegen die Felder der Einstellungen und legt bei `new_topic` das Thema an.
pub(crate) fn resolve(
    repo: &Repo<'_>,
    actor: &Actor,
    target: &Target,
    known: &[String],
) -> Result<Resolved> {
    let ws = actor.workspace_id();
    match (&target.topic, &target.field, &target.new_topic) {
        (Some(topic), None, None) => {
            let field = repo
                .topic_field_of(ws, *topic)?
                .filter(|f| known.contains(f))
                .ok_or_else(|| invalid("target", "unknown topic"))?;
            crate::visibility::ensure_field(actor, known, &field)?;
            Ok(Resolved {
                field,
                topic: Some(*topic),
            })
        }
        (None, Some(field), new_topic) => {
            if !known.contains(field) {
                return Err(invalid("target", format!("unknown field `{field}`")));
            }
            crate::visibility::ensure_field(actor, known, field)?;
            let topic = match new_topic {
                Some(name) => Some(ensure_topic(repo, actor, field, name)?.0),
                None => None,
            };
            Ok(Resolved {
                field: field.clone(),
                topic,
            })
        }
        _ => Err(invalid(
            "target",
            "exactly one of `topic`, `field`, or `field` with `new_topic`",
        )),
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewTopic {
    pub name: String,
    /// ID des Felds.
    pub field: String,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TopicPatch {
    pub name: Option<String>,
    /// Neues Feld; alle Einträge ziehen mit.
    pub field: Option<String>,
    pub version: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MergeRequest {
    /// Das Thema, das alles übernimmt.
    pub into: Id,
    pub version: Option<i64>,
}

fn write_access(actor: &Actor) -> Result<()> {
    if actor.has(Scope::NotesWrite) || actor.has(Scope::KnowledgeWrite) {
        Ok(())
    } else {
        crate::require(actor, Scope::NotesWrite)?;
        Err(Error::Forbidden(Scope::NotesWrite))
    }
}

/// Alle Einträge eines Themas müssen frei sein, bevor es bewegt wird (423, alle oder keiner).
fn ensure_topic_unlocked(repo: &Repo<'_>, actor: &Actor, topic: Id) -> Result<()> {
    let entries: Vec<_> = repo
        .topic_entries(topic)?
        .into_iter()
        .map(|(k, id)| {
            let kind = if k == "note" {
                EntryKind::Note
            } else {
                EntryKind::Knowledge
            };
            (kind, id)
        })
        .collect();
    ensure_unlocked(repo, actor, &entries)
}

impl Service {
    /// Thema aus ID oder Name. Ein Name ohne Feld gilt nur, wenn er genau einmal vorkommt;
    /// sonst 409 `ambiguous` mit allen Treffern und ihren Feldern, nichts wird geraten.
    pub fn resolve_topic(&self, actor: &Actor, topic: &str, in_field: Option<&str>) -> Result<Id> {
        let ws = actor.workspace_id();
        let known = self.known_fields(actor)?;
        if let Ok(id) = topic.trim().parse::<Id>() {
            return self.store.read(|repo| {
                crate::visibility::ensure_topic_visible(repo, actor, &known, id)?;
                repo.topic_field_of(ws, id)?
                    .map(|_| id)
                    .ok_or(Error::NotFound)
            });
        }
        let norm = normalize_entity_name(topic);
        let mut hits: Vec<_> = self.store.read(|repo| {
            Ok::<_, Error>(
                repo.list_topics(ws)?
                    .into_iter()
                    .filter(|t| normalize_entity_name(&t.name) == norm)
                    .filter(|t| in_field.is_none_or(|f| t.field_id == f))
                    .filter(|t| crate::visibility::field_visible(actor, &known, &t.field_id))
                    .collect(),
            )
        })?;
        match hits.len() {
            0 => Err(Error::NotFound),
            1 => Ok(hits.remove(0).id),
            _ => Err(Error::Ambiguous {
                candidates: hits
                    .into_iter()
                    .map(|t| EntityCandidate {
                        id: t.id,
                        name: t.name,
                        entity_type: "topic".into(),
                        field: Some(t.field_id),
                    })
                    .collect(),
            }),
        }
    }

    fn topic_view(&self, actor: &Actor, id: Id) -> Result<TopicView> {
        let ws = actor.workspace_id();
        if !actor.has(Scope::NotesRead) && !actor.has(Scope::KnowledgeRead) {
            // Ohne Leserecht nur die Grunddaten; die Änderung ist schon gespeichert.
            return self.store.read(|repo| {
                let t = repo
                    .list_topics(ws)?
                    .into_iter()
                    .find(|t| t.id == id)
                    .ok_or(Error::NotFound)?;
                Ok(TopicView {
                    id,
                    name: t.name,
                    field: t.field_id,
                    entries: repo.topic_entry_count(id)?,
                    new_entries: 0,
                    updated_at: t.updated_at,
                    version: t.version,
                })
            });
        }
        self.list_fields(actor)?
            .fields
            .into_iter()
            .flat_map(|f| f.topics)
            .find(|t| t.id == id)
            .ok_or(Error::NotFound)
    }

    /// Legt ein Thema in einem Feld an (Agenten dürfen das). Ein vorhandener Name im Feld
    /// ist `topic_exists`.
    pub fn create_topic(&self, actor: &Actor, input: NewTopic) -> Result<TopicView> {
        write_access(actor)?;
        let known = self.known_fields(actor)?;
        if !known.contains(&input.field) {
            return Err(invalid("field", format!("unknown field `{}`", input.field)));
        }
        crate::visibility::ensure_field(actor, &known, &input.field)?;
        let id = self.notify(self.store.write(|repo| {
            let (id, created) = ensure_topic(repo, actor, &input.field, &input.name)?;
            if created {
                Ok(id)
            } else {
                Err(Error::TopicExists { existing: id })
            }
        }))?;
        self.topic_view(actor, id)
    }

    /// Benennt ein Thema um oder verschiebt es in ein anderes Feld. Einträge und feste
    /// Regeln ziehen mit, ihre `version` bleibt.
    pub fn update_topic(&self, actor: &Actor, id: Id, patch: TopicPatch) -> Result<TopicView> {
        write_access(actor)?;
        if patch.name.is_none() && patch.field.is_none() {
            return Err(invalid("name", "give `name`, `field` or both"));
        }
        let known = self.known_fields(actor)?;
        let ws = actor.workspace_id();
        self.notify(self.store.write(|repo| {
            let e = repo.get_entity(ws, id)?.ok_or(Error::NotFound)?;
            let field = repo.topic_field_of(ws, id)?.ok_or(Error::NotFound)?;
            crate::visibility::ensure_field(actor, &known, &field)?;
            check_version(patch.version, e.version)?;
            let name = match &patch.name {
                Some(n) => topic_name(n)?,
                None => e.name.clone(),
            };
            let new_field = patch.field.clone().unwrap_or_else(|| field.clone());
            if !known.contains(&new_field) {
                return Err(invalid("field", format!("unknown field `{new_field}`")));
            }
            crate::visibility::ensure_field(actor, &known, &new_field)?;
            let norm = normalize_entity_name(&name);
            if let Some(other) = repo.topic_by_name_in_field(ws, &new_field, &norm)?
                && other != id
            {
                return Err(Error::TopicExists { existing: other });
            }
            if name == e.name && new_field == field {
                return Ok(());
            }
            if new_field != field {
                ensure_topic_unlocked(repo, actor, id)?;
            }
            let ts = now();
            let version = repo.rename_entity(ws, id, &name, &norm, ts)?;
            if new_field != field {
                repo.set_topic_field(ws, id, &new_field)?;
                repo.refield_rules(ws, id, &new_field, ts)?;
            }
            audit::record(
                repo,
                actor,
                EntityKind::Entity,
                id,
                version,
                &serde_json::json!({ "id": id, "name": name, "field": new_field }),
                "update",
                ts,
            )
        }))?;
        self.topic_view(actor, id)
    }

    /// Legt `from` in `into` zusammen: Einträge und Regeln wandern, Name wird Alias, `from`
    /// verschwindet. Antwort ist das Ziel.
    pub fn merge_topic(&self, actor: &Actor, from: Id, req: MergeRequest) -> Result<TopicView> {
        write_access(actor)?;
        if from == req.into {
            return Err(invalid("into", "must differ from the merged topic"));
        }
        let ws = actor.workspace_id();
        let known = self.known_fields(actor)?;
        self.notify(self.store.write(|repo| {
            crate::visibility::ensure_topic_visible(repo, actor, &known, from)?;
            crate::visibility::ensure_topic_visible(repo, actor, &known, req.into)?;
            let a = repo.get_entity(ws, from)?.ok_or(Error::NotFound)?;
            let b = repo.get_entity(ws, req.into)?.ok_or(Error::NotFound)?;
            let target_field = repo.topic_field_of(ws, req.into)?.ok_or(Error::NotFound)?;
            repo.topic_field_of(ws, from)?.ok_or(Error::NotFound)?;
            ensure_topic_unlocked(repo, actor, from)?;
            check_version(req.version, a.version)?;
            let ts = now();
            repo.move_topic_entries(from, req.into, ts)?;
            repo.retarget_rules(ws, from, req.into, &target_field, ts)?;
            repo.merge_entity(ws, &a, &b, ts)?;
            repo.drop_topic_field(from)?;
            audit::record(
                repo,
                actor,
                EntityKind::Entity,
                from,
                a.version + 1,
                &serde_json::json!({ "id": from, "merged_into": req.into }),
                "merge",
                ts,
            )?;
            let merged = repo.get_entity(ws, req.into)?.ok_or(Error::NotFound)?;
            audit::record(
                repo,
                actor,
                EntityKind::Entity,
                req.into,
                merged.version,
                &serde_json::json!({ "id": req.into, "name": merged.name, "merged_from": from }),
                "merge",
                ts,
            )
        }))?;
        self.topic_view(actor, req.into)
    }

    /// Löscht ein leeres Thema ohne feste Regeln.
    pub fn delete_topic(&self, actor: &Actor, id: Id, version: Option<i64>) -> Result<()> {
        write_access(actor)?;
        crate::require_right(actor, blossom_domain::Right::Delete)?;
        let ws = actor.workspace_id();
        let known = self.known_fields(actor)?;
        self.notify(self.store.write(|repo| {
            crate::visibility::ensure_topic_visible(repo, actor, &known, id)?;
            let e = repo.get_entity(ws, id)?.ok_or(Error::NotFound)?;
            repo.topic_field_of(ws, id)?.ok_or(Error::NotFound)?;
            check_version(version, e.version)?;
            if repo.topic_entry_count(id)? > 0 {
                return Err(Error::conflict("topic still has entries", Some(e.version)));
            }
            if repo.list_rules(ws)?.iter().any(|r| r.topic_id == Some(id)) {
                return Err(Error::conflict("topic is used by a rule", Some(e.version)));
            }
            let ts = now();
            repo.delete_entity(ws, id, ts)?;
            repo.drop_topic_field(id)?;
            audit::record(
                repo,
                actor,
                EntityKind::Entity,
                id,
                e.version + 1,
                &serde_json::json!({ "id": id, "name": e.name }),
                "delete",
                ts,
            )
        }))
    }
}
