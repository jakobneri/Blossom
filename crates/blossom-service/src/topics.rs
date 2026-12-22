//! Themen: eine Entität mit einer Zuordnung zu einem Feld (ADR 0026, Punkt 3), und Ziele,
//! in die Einträge sortiert werden.

use blossom_domain::{Actor, Entity, Id, ValidationError, normalize_entity_name, now};
use blossom_store::{EntityKind, Repo};
use serde::{Deserialize, Serialize};

use crate::{Error, Result, audit};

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
            Ok(Resolved {
                field,
                topic: Some(*topic),
            })
        }
        (None, Some(field), new_topic) => {
            if !known.contains(field) {
                return Err(invalid("target", format!("unknown field `{field}`")));
            }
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
