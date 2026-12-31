//! Felder umbauen (ADR 0033): Blossom legt ähnliche Felder zusammen, teilt ein zu großes Feld
//! und löst ein kaum genutztes auf. Regelbasiert, ohne Modell und ohne Agent. Jeder Umbau steht
//! mit Begründung im Protokoll und lässt sich ganz zurücknehmen.

use std::collections::{HashMap, HashSet};

use blossom_domain::{Actor, Id, NodeKind, REL_PART_OF, Scope, Source, Timestamp, now};
use blossom_store::{FullPlacement, Repo, ReshapeRow};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::settings::{
    self, FieldConfig,
    grow::{AUTO_TARGET, save_fields},
};
use crate::{Error, Result, Service};

const DAY_MS: Timestamp = 86_400_000;
/// Erst ab so vielen zugeordneten Einträgen wird überhaupt umgebaut.
pub(crate) const MIN_TOTAL: i64 = 30;
/// Zwischen zwei Umbauten liegen mindestens so viele Tage.
const INTERVAL_DAYS: Timestamp = 7;
/// So oft wird höchstens geprüft, ob etwas zu tun ist.
pub(crate) const CHECK_EVERY_DAYS: Timestamp = 1;
const MERGE_SIMILARITY: f64 = 0.6;
const MERGE_MIN_ENTRIES: i64 = 3;
const MERGE_MIN_PROFILE: usize = 3;
const SPLIT_MIN_FIELD: i64 = 25;
const SPLIT_FIELD_SHARE: f64 = 0.4;
const SPLIT_MIN_TOPIC: i64 = 10;
const SPLIT_TOPIC_SHARE: f64 = 0.3;
const SPLIT_KEEP: i64 = 8;
const DISSOLVE_MAX: i64 = 2;
const DISSOLVE_IDLE_DAYS: Timestamp = 30;
const DISSOLVE_TARGET_SIMILARITY: f64 = 0.3;
const MIN_FIELDS_TO_DISSOLVE: usize = 3;
const LOG_LIMIT: i64 = 50;

#[derive(Debug, Clone)]
pub(crate) struct TopicFacts {
    pub id: Id,
    pub name: String,
    /// Einträge im Thema selbst.
    pub entries: i64,
    pub pinned: bool,
    pub parent: Option<Id>,
}

#[derive(Debug, Clone)]
pub(crate) struct FieldFacts {
    pub cfg: FieldConfig,
    /// Alle Einträge des Felds, über Themen und direkt.
    pub entries: i64,
    pub newest: Timestamp,
    /// Gesperrte Einträge, feste Regeln oder das Schloss: das Feld bleibt.
    pub pinned: bool,
    pub topics: Vec<TopicFacts>,
    /// Welche Entitäten die Einträge erwähnen, mit Zahl der Einträge.
    pub profile: HashMap<Id, i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Plan {
    Merge {
        from: String,
        into: String,
        similarity: f64,
    },
    Split {
        field: String,
        topic: Id,
        name: String,
    },
    Dissolve {
        field: String,
        into: Option<String>,
        similarity: f64,
    },
}

impl Plan {
    /// Kennung für „nicht noch einmal“: ein zurückgenommener Umbau kommt nicht gleich wieder.
    pub(crate) fn signature(&self) -> String {
        match self {
            Self::Merge { from, into, .. } => {
                let (a, b) = if from < into {
                    (from, into)
                } else {
                    (into, from)
                };
                format!("merge:{a}|{b}")
            }
            Self::Split { topic, .. } => format!("split:{topic}"),
            Self::Dissolve { field, .. } => format!("dissolve:{field}"),
        }
    }
}

fn cosine(a: &HashMap<Id, i64>, b: &HashMap<Id, i64>) -> f64 {
    let dot: f64 = a
        .iter()
        .filter_map(|(k, x)| b.get(k).map(|y| (*x as f64) * (*y as f64)))
        .sum();
    let norm = |m: &HashMap<Id, i64>| m.values().map(|v| (*v as f64).powi(2)).sum::<f64>().sqrt();
    let d = norm(a) * norm(b);
    if d == 0.0 { 0.0 } else { dot / d }
}

/// Einträge eines Themas samt der Themen darunter (innerhalb des Felds).
fn subtree(topics: &[TopicFacts], root: Id) -> (Vec<Id>, i64) {
    let mut ids = vec![root];
    let mut i = 0;
    while i < ids.len() {
        let cur = ids[i];
        for t in topics {
            if t.parent == Some(cur) && !ids.contains(&t.id) {
                ids.push(t.id);
            }
        }
        i += 1;
    }
    let total = topics
        .iter()
        .filter(|t| ids.contains(&t.id))
        .map(|t| t.entries)
        .sum();
    (ids, total)
}

/// Entscheidet rein, ob und was umgebaut wird: höchstens eins, in fester Reihenfolge
/// (zusammenlegen, teilen, auflösen), bei Gleichstand nach Namen.
pub(crate) fn plan(
    facts: &[FieldFacts],
    now: Timestamp,
    blocked: &HashSet<String>,
) -> Option<Plan> {
    let total: i64 = facts.iter().map(|f| f.entries).sum();
    if total < MIN_TOTAL {
        return None;
    }
    let free = |p: Plan| (!blocked.contains(&p.signature())).then_some(p);

    // Zusammenlegen: das kleinere Feld geht im größeren auf.
    let mut pairs: Vec<(f64, &FieldFacts, &FieldFacts)> = Vec::new();
    for (i, a) in facts.iter().enumerate() {
        for b in &facts[i + 1..] {
            if a.entries < MERGE_MIN_ENTRIES
                || b.entries < MERGE_MIN_ENTRIES
                || a.profile.len() < MERGE_MIN_PROFILE
                || b.profile.len() < MERGE_MIN_PROFILE
            {
                continue;
            }
            let sim = cosine(&a.profile, &b.profile);
            if sim >= MERGE_SIMILARITY {
                // from = das kleinere (bei Gleichstand das spätere in der Liste).
                let (small, big) = if a.entries < b.entries {
                    (a, b)
                } else {
                    (b, a)
                };
                if !small.pinned {
                    pairs.push((sim, small, big));
                }
            }
        }
    }
    pairs.sort_by(|x, y| {
        y.0.total_cmp(&x.0)
            .then_with(|| x.1.cfg.id.cmp(&y.1.cfg.id))
            .then_with(|| x.2.cfg.id.cmp(&y.2.cfg.id))
    });
    for (sim, small, big) in pairs {
        if let Some(p) = free(Plan::Merge {
            from: small.cfg.id.clone(),
            into: big.cfg.id.clone(),
            similarity: sim,
        }) {
            return Some(p);
        }
    }

    // Teilen: ein sehr großes Feld gibt sein größtes Thema als eigenes Feld ab.
    if facts.len() < AUTO_TARGET {
        let mut big: Vec<&FieldFacts> = facts
            .iter()
            .filter(|f| {
                !f.cfg.lock
                    && f.entries >= SPLIT_MIN_FIELD
                    && f.entries as f64 >= SPLIT_FIELD_SHARE * total as f64
            })
            .collect();
        big.sort_by(|a, b| {
            b.entries
                .cmp(&a.entries)
                .then_with(|| a.cfg.id.cmp(&b.cfg.id))
        });
        for f in big {
            let mut cands: Vec<(i64, &TopicFacts)> = f
                .topics
                .iter()
                .filter(|t| !t.pinned)
                .filter_map(|t| {
                    let (ids, n) = subtree(&f.topics, t.id);
                    let clean = ids.iter().all(|i| {
                        f.topics
                            .iter()
                            .find(|x| x.id == *i)
                            .is_some_and(|x| !x.pinned)
                    });
                    (clean
                        && n >= SPLIT_MIN_TOPIC
                        && n as f64 >= SPLIT_TOPIC_SHARE * f.entries as f64
                        && f.entries - n >= SPLIT_KEEP)
                        .then_some((n, t))
                })
                .collect();
            cands.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
            for (_, t) in cands {
                let taken = facts
                    .iter()
                    .any(|x| x.cfg.name.to_lowercase() == t.name.to_lowercase());
                if taken || !settings::valid_field_name(&t.name) {
                    continue;
                }
                if let Some(p) = free(Plan::Split {
                    field: f.cfg.id.clone(),
                    topic: t.id,
                    name: t.name.clone(),
                }) {
                    return Some(p);
                }
            }
        }
    }

    // Auflösen: kaum genutzt und lange nicht angefasst.
    if facts.len() >= MIN_FIELDS_TO_DISSOLVE {
        let mut small: Vec<&FieldFacts> = facts
            .iter()
            .filter(|f| {
                !f.pinned
                    && (1..=DISSOLVE_MAX).contains(&f.entries)
                    && now - f.newest > DISSOLVE_IDLE_DAYS * DAY_MS
            })
            .collect();
        small.sort_by(|a, b| a.cfg.id.cmp(&b.cfg.id));
        for f in small {
            let best = facts
                .iter()
                .filter(|o| o.cfg.id != f.cfg.id)
                .map(|o| (cosine(&f.profile, &o.profile), o))
                .filter(|(s, _)| *s >= DISSOLVE_TARGET_SIMILARITY)
                .max_by(|a, b| {
                    a.0.total_cmp(&b.0)
                        .then_with(|| b.1.cfg.id.cmp(&a.1.cfg.id))
                });
            let p = Plan::Dissolve {
                field: f.cfg.id.clone(),
                into: best.map(|(_, o)| o.cfg.id.clone()),
                similarity: best.map_or(0.0, |(s, _)| s),
            };
            if let Some(p) = free(p) {
                return Some(p);
            }
        }
    }
    None
}

// ---- Rücknahme: alles, was zum Zurücksetzen nötig ist -------------------------------------

#[derive(Debug, Default, Serialize, Deserialize)]
struct Undo {
    added: Vec<FieldConfig>,
    removed: Vec<RemovedField>,
    topics: Vec<TopicMove>,
    placements: Vec<PlacementMove>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RemovedField {
    index: usize,
    field: FieldConfig,
}

#[derive(Debug, Serialize, Deserialize)]
struct TopicMove {
    topic: Id,
    from: Option<String>,
    to: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PlacementJson {
    kind: String,
    entry: Id,
    topic: Option<Id>,
    field: Option<String>,
    origin: String,
    confidence: Option<f64>,
    updated_at: Timestamp,
}

#[derive(Debug, Serialize, Deserialize)]
struct PlacementMove {
    before: PlacementJson,
    to_field: Option<String>,
}

impl From<&FullPlacement> for PlacementJson {
    fn from(p: &FullPlacement) -> Self {
        Self {
            kind: p.kind.clone(),
            entry: p.entry_id,
            topic: p.topic_id,
            field: p.field_id.clone(),
            origin: p.origin.clone(),
            confidence: p.confidence,
            updated_at: p.updated_at,
        }
    }
}

impl From<PlacementJson> for FullPlacement {
    fn from(p: PlacementJson) -> Self {
        Self {
            kind: p.kind,
            entry_id: p.entry,
            topic_id: p.topic,
            field_id: p.field,
            origin: p.origin,
            confidence: p.confidence,
            updated_at: p.updated_at,
        }
    }
}

/// Ein Umbau, wie ihn die Oberfläche zeigt.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ReshapeView {
    pub id: Id,
    /// `merge`, `split` oder `dissolve`.
    pub kind: String,
    /// Was und warum: Namen der Felder, Zahl der betroffenen Einträge, Ähnlichkeit.
    #[schema(value_type = Object)]
    pub summary: Json,
    pub created_at: Timestamp,
    pub undone_at: Option<Timestamp>,
}

fn view(r: ReshapeRow) -> ReshapeView {
    ReshapeView {
        id: r.id,
        kind: r.kind,
        summary: serde_json::from_str(&r.summary).unwrap_or(Json::Null),
        created_at: r.created_at,
        undone_at: r.undone_at,
    }
}

// ---- Fakten aus der Datenbank --------------------------------------------------------------

pub(crate) fn load_facts(
    repo: &Repo<'_>,
    actor: &Actor,
    fields: &[FieldConfig],
) -> Result<Vec<FieldFacts>> {
    let ws = actor.workspace_id();
    let counts = repo.placement_counts(ws, actor.owner_id, 0, true, true)?;
    let topics = repo.list_topics(ws)?;
    let parent: HashMap<Id, Id> = repo
        .all_edges(ws)?
        .into_iter()
        .filter(|e| e.relation == REL_PART_OF && e.src_kind == NodeKind::Entity)
        .map(|e| (e.src_id, e.dst_id))
        .collect();
    let locked = repo.locked_by_field(ws)?;
    let mut profiles: HashMap<String, HashMap<Id, i64>> = HashMap::new();
    for (field, entity, n) in repo.field_mentions(ws)? {
        profiles.entry(field).or_default().insert(entity, n);
    }
    let mut out = Vec::new();
    for cfg in fields {
        let mut entries = 0;
        let mut newest = 0;
        let mut per_topic: HashMap<Id, i64> = HashMap::new();
        for c in counts
            .iter()
            .filter(|c| c.field_id.as_deref() == Some(cfg.id.as_str()))
        {
            entries += c.entries;
            newest = newest.max(c.newest);
            if let Some(t) = c.topic_id {
                *per_topic.entry(t).or_default() += c.entries;
            }
        }
        let locked_here = locked
            .iter()
            .filter(|(_, f, _)| f.as_deref() == Some(cfg.id.as_str()))
            .map(|(_, _, n)| *n)
            .sum::<i64>();
        let locked_topics: HashSet<Id> = locked
            .iter()
            .filter(|(_, f, _)| f.as_deref() == Some(cfg.id.as_str()))
            .filter_map(|(t, _, _)| *t)
            .collect();
        let rules = repo.field_rule_count(ws, &cfg.id)?;
        let topic_ids: HashSet<Id> = topics
            .iter()
            .filter(|t| t.field_id == cfg.id)
            .map(|t| t.id)
            .collect();
        out.push(FieldFacts {
            cfg: cfg.clone(),
            entries,
            newest,
            pinned: cfg.lock || locked_here > 0 || rules > 0,
            topics: topics
                .iter()
                .filter(|t| t.field_id == cfg.id)
                .map(|t| TopicFacts {
                    id: t.id,
                    name: t.name.clone(),
                    entries: per_topic.get(&t.id).copied().unwrap_or(0),
                    pinned: locked_topics.contains(&t.id),
                    parent: parent.get(&t.id).copied().filter(|p| topic_ids.contains(p)),
                })
                .collect(),
            profile: profiles.remove(&cfg.id).unwrap_or_default(),
        });
    }
    Ok(out)
}

// ---- Anwenden --------------------------------------------------------------------------------

fn name_of(fields: &[FieldConfig], id: &str) -> String {
    fields
        .iter()
        .find(|f| f.id == id)
        .map_or_else(|| id.to_owned(), |f| f.name.clone())
}

/// Läuft in der Transaktion des Aufrufers. `true`, wenn umgebaut wurde.
pub(crate) fn run(repo: &Repo<'_>, actor: &Actor) -> Result<bool> {
    let owner = actor.owner_id;
    let ws = actor.workspace_id();
    let (toml, version) = match repo.get_settings(owner)? {
        Some((t, v, _)) => (t, v),
        None => return Ok(false),
    };
    let on = |key: &str| {
        settings::effective(Some(&toml), key)
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    };
    if !on("ui.fields_auto") || !on("ui.fields_reshape") {
        return Ok(false);
    }
    let ts = now();
    let log = repo.list_reshapes(ws, LOG_LIMIT)?;
    if log
        .first()
        .is_some_and(|r| ts - r.created_at < INTERVAL_DAYS * DAY_MS)
    {
        return Ok(false);
    }
    let blocked: HashSet<String> = log
        .iter()
        .filter(|r| r.undone_at.is_some())
        .map(|r| r.signature.clone())
        .collect();
    let fields = settings::fields_in(Some(&toml));
    let facts = load_facts(repo, actor, &fields)?;
    let Some(plan) = plan(&facts, ts, &blocked) else {
        return Ok(false);
    };
    execute(repo, actor, &plan, &toml, version, &fields, &facts, ts)?;
    Ok(true)
}

/// Führt einen beschlossenen Umbau aus und schreibt Protokoll und Audit.
#[allow(clippy::too_many_arguments)] // alles Teile eines Laufs
fn execute(
    repo: &Repo<'_>,
    actor: &Actor,
    plan: &Plan,
    toml: &str,
    version: i64,
    fields: &[FieldConfig],
    facts: &[FieldFacts],
    ts: Timestamp,
) -> Result<()> {
    let ws = actor.workspace_id();
    let (kind, summary, undo, next) = apply(repo, actor, plan, fields, facts, ts)?;
    save_fields(repo, actor, toml, version, &next)?;
    repo.insert_reshape(
        ws,
        &ReshapeRow {
            id: Id::new(),
            kind: kind.into(),
            summary: summary.to_string(),
            undo: serde_json::to_string(&undo).map_err(Error::internal)?,
            signature: plan.signature(),
            created_at: ts,
            undone_at: None,
        },
    )?;
    repo.insert_audit(ws, actor.client_id, "field.reshape", &plan.signature(), ts)?;
    Ok(())
}

fn move_topics(
    repo: &Repo<'_>,
    ws: Id,
    topics: &[Id],
    from: &str,
    to: Option<&str>,
    undo: &mut Undo,
    ts: Timestamp,
) -> Result<()> {
    for t in topics {
        match to {
            Some(f) => {
                repo.set_topic_field(ws, *t, f)?;
                repo.refield_rules(ws, *t, f, ts)?;
            }
            None => repo.drop_topic_field(*t)?,
        }
        undo.topics.push(TopicMove {
            topic: *t,
            from: Some(from.to_owned()),
            to: to.map(str::to_owned),
        });
    }
    Ok(())
}

fn move_direct(
    repo: &Repo<'_>,
    ws: Id,
    from: &str,
    to: Option<&str>,
    undo: &mut Undo,
    ts: Timestamp,
) -> Result<i64> {
    let rows = repo.direct_placements(ws, from)?;
    let n = rows.len() as i64;
    for row in rows {
        let before = PlacementJson::from(&row);
        match to {
            Some(f) => {
                let mut moved = row.clone();
                moved.field_id = Some(f.to_owned());
                moved.updated_at = ts;
                repo.restore_placement(ws, &moved)?;
            }
            None => repo.delete_placement(ws, &row.kind, row.entry_id)?,
        }
        undo.placements.push(PlacementMove {
            before,
            to_field: to.map(str::to_owned),
        });
    }
    Ok(n)
}

fn apply(
    repo: &Repo<'_>,
    actor: &Actor,
    plan: &Plan,
    fields: &[FieldConfig],
    facts: &[FieldFacts],
    ts: Timestamp,
) -> Result<(&'static str, Json, Undo, Vec<FieldConfig>)> {
    let ws = actor.workspace_id();
    let mut undo = Undo::default();
    let mut next: Vec<FieldConfig> = fields.to_vec();
    let facts_of = |id: &str| facts.iter().find(|f| f.cfg.id == id);
    let remove_field = |next: &mut Vec<FieldConfig>, undo: &mut Undo, id: &str| {
        if let Some(i) = next.iter().position(|f| f.id == id) {
            undo.removed.push(RemovedField {
                index: i,
                field: next.remove(i),
            });
        }
    };
    match plan {
        Plan::Merge {
            from,
            into,
            similarity,
        } => {
            let topics: Vec<Id> = facts_of(from)
                .map(|f| f.topics.iter().map(|t| t.id).collect())
                .unwrap_or_default();
            move_topics(repo, ws, &topics, from, Some(into), &mut undo, ts)?;
            move_direct(repo, ws, from, Some(into), &mut undo, ts)?;
            let entries = facts_of(from).map_or(0, |f| f.entries);
            remove_field(&mut next, &mut undo, from);
            Ok((
                "merge",
                json!({
                    "kind": "merge",
                    "from": { "id": from, "name": name_of(fields, from) },
                    "into": { "id": into, "name": name_of(fields, into) },
                    "entries": entries,
                    "similarity": (similarity * 100.0).round() / 100.0,
                }),
                undo,
                next,
            ))
        }
        Plan::Dissolve {
            field,
            into,
            similarity,
        } => {
            let topics: Vec<Id> = facts_of(field)
                .map(|f| f.topics.iter().map(|t| t.id).collect())
                .unwrap_or_default();
            move_topics(repo, ws, &topics, field, into.as_deref(), &mut undo, ts)?;
            move_direct(repo, ws, field, into.as_deref(), &mut undo, ts)?;
            let entries = facts_of(field).map_or(0, |f| f.entries);
            remove_field(&mut next, &mut undo, field);
            Ok((
                "dissolve",
                json!({
                    "kind": "dissolve",
                    "field": { "id": field, "name": name_of(fields, field) },
                    "into": into.as_ref().map(|i| json!({ "id": i, "name": name_of(fields, i) })),
                    "entries": entries,
                    "similarity": (similarity * 100.0).round() / 100.0,
                }),
                undo,
                next,
            ))
        }
        Plan::Split { field, topic, name } => {
            let f = facts_of(field).ok_or_else(|| Error::internal("field vanished"))?;
            let (ids, entries) = subtree(&f.topics, *topic);
            let mut made = settings::new_auto_field(&next, name);
            made.lock = false;
            let new_id = made.id.clone();
            move_topics(repo, ws, &ids, field, Some(&new_id), &mut undo, ts)?;
            undo.added.push(made.clone());
            next.push(made);
            Ok((
                "split",
                json!({
                    "kind": "split",
                    "field": { "id": field, "name": name_of(fields, field) },
                    "into": { "id": new_id, "name": name },
                    "entries": entries,
                    "share": ((f.entries as f64 / facts.iter().map(|x| x.entries).sum::<i64>() as f64) * 100.0).round() / 100.0,
                }),
                undo,
                next,
            ))
        }
    }
}

fn only_user(actor: &Actor) -> Result<()> {
    if actor.source == Source::Agent {
        return Err(Error::UserOnly);
    }
    crate::require(actor, Scope::NotesWrite)
}

impl Service {
    /// Prüft höchstens einmal am Tag, ob ein Umbau fällig ist, und baut dann um. Nur auf
    /// Aufruf des Nutzers (nie durch einen Agenten). `true`, wenn sich etwas geändert hat.
    pub(crate) fn reshape_if_due(&self, actor: &Actor) -> Result<bool> {
        let key = format!("reshape-check:{}", actor.workspace_id());
        let ts = now();
        if self
            .store
            .read(|r| r.meta_get(&key))?
            .is_some_and(|last| ts - last < CHECK_EVERY_DAYS * DAY_MS)
        {
            return Ok(false);
        }
        let changed = self.store.write(|repo| {
            let changed = run(repo, actor)?;
            repo.meta_set(&key, ts)?;
            Ok::<_, Error>(changed)
        })?;
        if changed {
            self.notify(Ok(()))?;
        }
        Ok(changed)
    }

    /// Die letzten Umbauten, neueste zuerst.
    pub fn list_reshapes(&self, actor: &Actor) -> Result<Vec<ReshapeView>> {
        crate::require_right(actor, blossom_domain::Right::Read)?;
        crate::require(actor, Scope::NotesRead)?;
        let rows = self
            .store
            .read(|r| r.list_reshapes(actor.workspace_id(), LOG_LIMIT))?;
        Ok(rows.into_iter().map(view).collect())
    }

    /// Nimmt einen Umbau zurück: Felder, Themen, Zuordnungen und Regeln. Was der Nutzer seither
    /// selbst geändert hat, bleibt. Der Umbau kommt danach nicht gleich wieder.
    pub fn undo_reshape(&self, actor: &Actor, id: Id) -> Result<ReshapeView> {
        only_user(actor)?;
        let ws = actor.workspace_id();
        let done = self.store.write(|repo| {
            let row = repo.get_reshape(ws, id)?.ok_or(Error::NotFound)?;
            if row.undone_at.is_some() {
                return Ok::<_, Error>(row);
            }
            let undo: Undo = serde_json::from_str(&row.undo).map_err(Error::internal)?;
            let ts = now();
            for m in &undo.topics {
                let current = repo.topic_field_of(ws, m.topic)?;
                if current != m.to {
                    continue; // seither anders gesetzt: bleibt
                }
                match &m.from {
                    Some(f) => {
                        repo.set_topic_field(ws, m.topic, f)?;
                        repo.refield_rules(ws, m.topic, f, ts)?;
                    }
                    None => repo.drop_topic_field(m.topic)?,
                }
            }
            for m in undo.placements {
                let now_row = repo.get_full_placement(ws, &m.before.kind, m.before.entry)?;
                let untouched = match (&m.to_field, &now_row) {
                    (Some(f), Some(r)) => r.field_id.as_deref() == Some(f.as_str()),
                    (None, None) => true,
                    _ => false,
                };
                if untouched {
                    repo.restore_placement(ws, &FullPlacement::from(m.before))?;
                }
            }
            let (toml, version) = match repo.get_settings(actor.owner_id)? {
                Some((t, v, _)) => (t, v),
                None => (settings::SETTINGS_HEADER.to_owned(), 0),
            };
            let mut fields = settings::fields_in(Some(&toml));
            for f in &undo.added {
                let (topics, entries) = repo.field_usage(ws, &f.id)?;
                if topics == 0 && entries == 0 {
                    fields.retain(|x| x.id != f.id);
                }
            }
            let mut removed = undo.removed;
            removed.sort_by_key(|r| r.index);
            for r in removed {
                if !fields.iter().any(|x| x.id == r.field.id) {
                    let at = r.index.min(fields.len());
                    fields.insert(at, r.field);
                }
            }
            save_fields(repo, actor, &toml, version, &fields)?;
            repo.mark_reshape_undone(ws, id, ts)?;
            repo.insert_audit(
                ws,
                actor.client_id,
                "field.reshape.undo",
                &row.signature,
                ts,
            )?;
            Ok(ReshapeRow {
                undone_at: Some(ts),
                ..row
            })
        });
        Ok(view(self.notify(done)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(id: &str, name: &str) -> FieldConfig {
        FieldConfig {
            id: id.into(),
            name: name.into(),
            color: "#b4c3d0".into(),
            color_dark: "auto".into(),
            text: "auto".into(),
            text_dark: "auto".into(),
            weight_day: 1.0,
            weight_evening: 1.0,
            auto: false,
            lock: false,
        }
    }

    fn field(id: &str, entries: i64, profile: &[(Id, i64)]) -> FieldFacts {
        FieldFacts {
            cfg: cfg(id, id),
            entries,
            newest: 0,
            pinned: false,
            topics: Vec::new(),
            profile: profile.iter().copied().collect(),
        }
    }

    fn topic(name: &str, entries: i64, parent: Option<Id>) -> TopicFacts {
        TopicFacts {
            id: Id::new(),
            name: name.into(),
            entries,
            pinned: false,
            parent,
        }
    }

    const NOW: Timestamp = 400 * DAY_MS;

    fn ents(n: usize) -> Vec<Id> {
        (0..n).map(|_| Id::new()).collect()
    }

    #[test]
    fn small_instances_are_left_alone() {
        let e = ents(4);
        let p: Vec<(Id, i64)> = e.iter().map(|i| (*i, 2)).collect();
        let facts = [field("a", 10, &p), field("b", 10, &p)];
        assert_eq!(plan(&facts, NOW, &HashSet::new()), None);
    }

    #[test]
    fn similar_fields_merge_the_smaller_into_the_larger() {
        let e = ents(6);
        let p: Vec<(Id, i64)> = e.iter().map(|i| (*i, 2)).collect();
        let other: Vec<(Id, i64)> = ents(5).into_iter().map(|i| (i, 2)).collect();
        let facts = [
            field("netz", 30, &p),
            field("wlan", 8, &p),
            field("garten", 20, &other),
        ];
        assert_eq!(
            plan(&facts, NOW, &HashSet::new()),
            Some(Plan::Merge {
                from: "wlan".into(),
                into: "netz".into(),
                similarity: cosine(&p.iter().copied().collect(), &p.iter().copied().collect())
            })
        );
    }

    #[test]
    fn locked_fields_are_never_absorbed_and_undone_merges_do_not_return() {
        let e = ents(6);
        let p: Vec<(Id, i64)> = e.iter().map(|i| (*i, 2)).collect();
        let mut small = field("wlan", 8, &p);
        small.pinned = true;
        let facts = [field("netz", 30, &p), small];
        assert_eq!(plan(&facts, NOW, &HashSet::new()), None);
        let facts = [field("netz", 30, &p), field("wlan", 8, &p)];
        let blocked = HashSet::from(["merge:netz|wlan".to_owned()]);
        assert_eq!(plan(&facts, NOW, &blocked), None);
    }

    #[test]
    fn a_dominant_field_gives_up_its_biggest_topic() {
        let mut big = field("projekte", 40, &[]);
        let sub = topic("Garten", 12, None);
        let child = topic("Beete", 3, Some(sub.id));
        big.topics = vec![sub.clone(), child, topic("Rest", 5, None)];
        let facts = [big, field("arbeit", 10, &[]), field("privat", 6, &[])];
        let p = plan(&facts, NOW, &HashSet::new());
        assert_eq!(
            p,
            Some(Plan::Split {
                field: "projekte".into(),
                topic: sub.id,
                name: "Garten".into()
            })
        );
        // Mit Schloss bleibt das Feld ganz.
        let mut locked = facts.clone();
        locked[0].cfg.lock = true;
        assert_eq!(plan(&locked, NOW, &HashSet::new()), None);
    }

    #[test]
    fn a_topic_with_a_locked_entry_stays() {
        let mut big = field("projekte", 40, &[]);
        let mut sub = topic("Garten", 12, None);
        sub.pinned = true;
        big.topics = vec![sub];
        let facts = [big, field("arbeit", 10, &[]), field("privat", 6, &[])];
        assert_eq!(plan(&facts, NOW, &HashSet::new()), None);
    }

    #[test]
    fn idle_tiny_fields_dissolve_into_the_closest_or_into_nothing() {
        let e = ents(4);
        let p: Vec<(Id, i64)> = e.iter().map(|i| (*i, 2)).collect();
        let mut tiny = field("rust", 1, &p[..2]);
        tiny.newest = NOW - 60 * DAY_MS;
        let facts = [
            field("projekte", 30, &p),
            field("arbeit", 12, &[]),
            tiny.clone(),
        ];
        assert_eq!(
            plan(&facts, NOW, &HashSet::new()),
            Some(Plan::Dissolve {
                field: "rust".into(),
                into: Some("projekte".into()),
                similarity: cosine(&tiny.profile, &facts[0].profile)
            })
        );
        // Ohne Verwandtes: Einträge werden frei.
        let lone = FieldFacts {
            profile: HashMap::new(),
            ..tiny.clone()
        };
        let facts = [field("projekte", 30, &p), field("arbeit", 12, &[]), lone];
        assert!(matches!(
            plan(&facts, NOW, &HashSet::new()),
            Some(Plan::Dissolve { into: None, .. })
        ));
        // Frisch genutzt: bleibt.
        let mut fresh = tiny;
        fresh.newest = NOW - DAY_MS;
        let facts = [field("projekte", 30, &p), field("arbeit", 12, &[]), fresh];
        assert_eq!(plan(&facts, NOW, &HashSet::new()), None);
    }

    // ---- mit Datenbank ----

    use blossom_domain::{Entity, NewNote};
    use blossom_store::Store;

    fn setup(fields: &[&str]) -> (Service, Actor) {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let user = svc.ensure_owner("r@example.com").unwrap();
        let a = Actor {
            owner_id: user,
            client_id: None,
            source: Source::Web,
            scopes: vec![Scope::Admin],
            rights: Default::default(),
        };
        let list: Vec<Json> = fields.iter().map(|n| json!({ "name": n })).collect();
        svc.update_settings(
            &a,
            crate::SettingsPatch {
                set: serde_json::from_value(json!({ "ui.fields": list })).unwrap(),
                ..Default::default()
            },
        )
        .unwrap();
        (svc, a)
    }

    fn notes(svc: &Service, a: &Actor, n: usize, target: (Option<Id>, Option<&str>)) {
        for i in 0..n {
            let id = svc
                .create_note(
                    a,
                    NewNote {
                        title: format!("N{}", Id::new()),
                        path: Some(format!("Ablage/{i}-{}.md", Id::new())),
                        body_md: "x".into(),
                        ..NewNote::default()
                    },
                )
                .unwrap()
                .id;
            svc.store
                .write(|r| r.set_placement(a.workspace_id(), "note", id, target, "user", None, 5))
                .unwrap();
        }
    }

    fn mk_topic(svc: &Service, a: &Actor, name: &str, field: &str) -> Id {
        let id = Id::new();
        let e = Entity {
            id,
            name: name.into(),
            entity_type: "topic".into(),
            aliases: vec![],
            summary: None,
            created_at: 1,
            updated_at: 1,
            version: 1,
        };
        svc.store
            .write(|r| {
                r.insert_entity(a.workspace_id(), &e, &normalize(name))?;
                r.set_topic_field(a.workspace_id(), id, field)
            })
            .unwrap();
        id
    }

    fn normalize(s: &str) -> String {
        blossom_domain::normalize_entity_name(s)
    }

    fn names(svc: &Service, a: &Actor) -> Vec<String> {
        svc.list_fields(a)
            .unwrap()
            .fields
            .into_iter()
            .map(|f| f.name)
            .collect()
    }

    fn big_project(svc: &Service, a: &Actor) -> Id {
        let garten = mk_topic(svc, a, "Garten", "projekte");
        notes(svc, a, 14, (Some(garten), None));
        notes(svc, a, 16, (None, Some("projekte")));
        notes(svc, a, 8, (None, Some("arbeit")));
        notes(svc, a, 4, (None, Some("privat")));
        garten
    }

    #[test]
    fn a_dominant_field_splits_and_the_undo_restores_everything() {
        let (svc, a) = setup(&["Projekte", "Arbeit", "Privat"]);
        let garten = big_project(&svc, &a);
        assert_eq!(names(&svc, &a), ["Projekte", "Arbeit", "Privat", "Garten"]);
        let ws = a.workspace_id();
        assert_eq!(
            svc.store.read(|r| r.topic_field_of(ws, garten)).unwrap(),
            Some("garten".into())
        );
        let log = svc.list_reshapes(&a).unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].kind, "split");
        assert_eq!(log[0].summary["entries"], 14);
        // Direkt gesetzte Einträge blieben im Feld.
        let v = svc.list_fields(&a).unwrap();
        assert_eq!(v.fields[0].entries, 16);
        assert_eq!(v.fields[3].entries, 14);
        // Zurücknehmen: alles wie vorher, und es kommt nicht gleich wieder.
        let undone = svc.undo_reshape(&a, log[0].id).unwrap();
        assert!(undone.undone_at.is_some());
        assert_eq!(names(&svc, &a), ["Projekte", "Arbeit", "Privat"]);
        assert_eq!(
            svc.store.read(|r| r.topic_field_of(ws, garten)).unwrap(),
            Some("projekte".into())
        );
        assert_eq!(svc.list_reshapes(&a).unwrap().len(), 1);
        // Zweimal zurücknehmen schadet nicht.
        svc.undo_reshape(&a, log[0].id).unwrap();
    }

    #[test]
    fn lock_switch_and_agents_keep_everything_as_it_is() {
        let (svc, a) = setup(&["Projekte", "Arbeit", "Privat"]);
        big_project(&svc, &a);
        // Der Agent löst nichts aus.
        let (_, token) = svc
            .create_api_token(
                a.owner_id,
                "bot",
                crate::ClientKind::Agent,
                &[Scope::NotesRead, Scope::NotesWrite],
            )
            .unwrap();
        let bot = svc.authenticate(&token).unwrap();
        assert_eq!(svc.list_fields(&bot).unwrap().fields.len(), 3);
        // Schloss am Feld.
        svc.update_settings(
            &a,
            crate::SettingsPatch {
                set: serde_json::from_value(json!({ "ui.fields.projekte.lock": true })).unwrap(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(names(&svc, &a).len(), 3);
        // Schalter aus.
        svc.update_settings(
            &a,
            crate::SettingsPatch {
                set: serde_json::from_value(
                    json!({ "ui.fields.projekte.lock": false, "ui.fields_reshape": false }),
                )
                .unwrap(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(names(&svc, &a).len(), 3);
        assert!(svc.list_reshapes(&a).unwrap().is_empty());
    }

    #[test]
    fn merge_and_dissolve_move_topics_and_direct_entries_and_undo_restores_them() {
        let (svc, a) = setup(&["Netz", "Wlan", "Arbeit"]);
        let ws = a.workspace_id();
        let wlan_topic = mk_topic(&svc, &a, "Router", "wlan");
        notes(&svc, &a, 3, (Some(wlan_topic), None));
        notes(&svc, &a, 2, (None, Some("wlan")));
        notes(&svc, &a, 20, (None, Some("netz")));
        let run = |plan: Plan| {
            svc.store
                .write(|repo| {
                    let (toml, version, _) = repo.get_settings(a.owner_id)?.unwrap();
                    let fields = settings::fields_in(Some(&toml));
                    let facts = load_facts(repo, &a, &fields)?;
                    execute(repo, &a, &plan, &toml, version, &fields, &facts, now())
                })
                .unwrap();
        };
        run(Plan::Merge {
            from: "wlan".into(),
            into: "netz".into(),
            similarity: 0.9,
        });
        assert_eq!(names(&svc, &a), ["Netz", "Arbeit"]);
        let v = svc.list_fields(&a).unwrap();
        assert_eq!(v.fields[0].entries, 25);
        let log = svc.list_reshapes(&a).unwrap();
        assert_eq!(log[0].summary["from"]["name"], "Wlan");
        svc.undo_reshape(&a, log[0].id).unwrap();
        assert_eq!(names(&svc, &a), ["Netz", "Wlan", "Arbeit"]);
        let v = svc.list_fields(&a).unwrap();
        assert_eq!((v.fields[0].entries, v.fields[1].entries), (20, 5));
        assert_eq!(
            svc.store
                .read(|r| r.topic_field_of(ws, wlan_topic))
                .unwrap(),
            Some("wlan".into())
        );
        // Auflösen ohne Ziel: Einträge werden frei, die Rücknahme holt sie zurück.
        run(Plan::Dissolve {
            field: "wlan".into(),
            into: None,
            similarity: 0.0,
        });
        let v = svc.list_fields(&a).unwrap();
        assert_eq!(names(&svc, &a), ["Netz", "Arbeit"]);
        assert_eq!(v.unassigned.entries, 5);
        let log = svc.list_reshapes(&a).unwrap();
        svc.undo_reshape(&a, log[0].id).unwrap();
        let v = svc.list_fields(&a).unwrap();
        assert_eq!((v.fields[1].entries, v.unassigned.entries), (5, 0));
    }
}
