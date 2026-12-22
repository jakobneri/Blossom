//! Zielvorschlag und Zuordnen (ADR 0026, Punkt 4, docs/neu/vertrag.md).

use std::collections::HashMap;

use blossom_domain::{Actor, Id, NewNote, Scope, Source, now};
use blossom_embed::{Kind, quantize, similarity_from_l2};
use blossom_store::{EntityKind, Repo};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    ConflictItem, Error, Result, Service,
    audit::record,
    entries::{EntrySummary, Suggestion, TopicRef},
    neu::{EntryKind, headline},
    rights::ensure_unlocked,
    rules::{best_rule, parsed, tokens},
    topics::{self, Resolved, Target},
};

/// Ab dieser Sicherheit ordnet der Server einen neuen Eintrag von selbst ein.
pub const AUTO_THRESHOLD: f64 = 0.75;
const MIN_NEIGHBOR_SIMILARITY: f64 = 0.6;
const NEIGHBORS: u32 = 30;
const MAX_ALTERNATIVES: usize = 3;
pub const MAX_ASSIGN_ITEMS: usize = 200;

/// `null` und „fehlt“ unterscheiden: `null` löst die Zuordnung.
fn nullable<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Option<Target>>, D::Error> {
    Ok(Some(Option::deserialize(d)?))
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssignItem {
    pub kind: EntryKind,
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i64>,
    /// Überschreibt `target` der Anfrage; `null` = nicht zugeordnet.
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<Target>)]
    pub target: Option<Option<Target>>,
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssignRequest {
    pub items: Vec<AssignItem>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<Target>)]
    pub target: Option<Option<Target>>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AssignResponse {
    pub items: Vec<EntrySummary>,
    /// Fertige Anfrage, die alles zurücknimmt.
    pub undo: AssignRequest,
    /// Angebot „Alles mit … immer hierher“; noch nicht belegt.
    pub rule_offer: Option<crate::rules::NewRule>,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SuggestRequest {
    pub text: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SuggestResponse {
    /// `null` = kein brauchbarer Hinweis, der Eintrag bliebe nicht zugeordnet.
    pub suggestion: Option<Suggestion>,
    pub alternatives: Vec<Suggestion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Spot {
    pub(crate) field: String,
    pub(crate) topic: Option<Id>,
}

fn invalid(field: &'static str, msg: &str) -> Error {
    Error::Validation(blossom_domain::ValidationError::new(field, msg))
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Wie viele Wörter des Themennamens im Text vorkommen müssen: alle, als Folge.
fn mentions(toks: &[String], name: &str) -> bool {
    let w = tokens(name);
    !w.is_empty() && toks.windows(w.len()).any(|win| win == w.as_slice())
}

impl Service {
    /// Macht aus einem Ziel einen Vorschlag mit Themenname.
    pub(crate) fn suggestion_of(
        &self,
        actor: &Actor,
        spot: Spot,
        c: f64,
        why: &str,
    ) -> Option<Suggestion> {
        let ws = actor.workspace_id();
        self.store
            .read(|repo| {
                let topic = match spot.topic {
                    Some(id) => repo
                        .get_entity(ws, id)?
                        .map(|e| TopicRef { id, name: e.name }),
                    None => None,
                };
                Ok::<_, Error>(Suggestion {
                    field: spot.field,
                    topic,
                    confidence: round(c),
                    reason: why.into(),
                })
            })
            .ok()
    }

    /// Ziel für einen Text: feste Regel, genannte Themen, dann Embeddings. Speichert nichts.
    pub fn suggest_target(&self, actor: &Actor, req: &SuggestRequest) -> Result<SuggestResponse> {
        if !actor.has(Scope::NotesRead) && !actor.has(Scope::KnowledgeRead) {
            crate::require(actor, Scope::NotesRead)?;
            return Err(Error::Forbidden(Scope::NotesRead));
        }
        let known = self.known_fields(actor)?;
        let title = req.title.clone().unwrap_or_else(|| headline(&req.text));
        let spots = self.ranked_spots(actor, &title, &req.text, &known)?;
        let ws = actor.workspace_id();
        let mut out: Vec<Suggestion> = Vec::new();
        self.store.read(|repo| {
            for (spot, confidence, reason) in spots {
                let topic = match spot.topic {
                    Some(id) => repo
                        .get_entity(ws, id)?
                        .map(|e| TopicRef { id, name: e.name }),
                    None => None,
                };
                out.push(Suggestion {
                    field: spot.field,
                    topic,
                    confidence: round(confidence),
                    reason: reason.into(),
                });
            }
            Ok::<_, Error>(())
        })?;
        let mut it = out.into_iter();
        let suggestion = it.next();
        Ok(SuggestResponse {
            suggestion,
            alternatives: it.take(MAX_ALTERNATIVES).collect(),
        })
    }

    /// Mögliche Ziele, bestes zuerst: (Ziel, Sicherheit, Grund).
    pub(crate) fn ranked_spots(
        &self,
        actor: &Actor,
        title: &str,
        text: &str,
        known: &[String],
    ) -> Result<Vec<(Spot, f64, &'static str)>> {
        let ws = actor.workspace_id();
        let qvec = self.embed.as_ref().and_then(|m| {
            m.embed(&[format!("{title}\n{text}").as_str()], Kind::Passage)
                .map_err(|e| tracing::debug!(error = %e, "suggest without vectors"))
                .ok()
                .and_then(|mut v| v.pop())
                .map(|v| quantize(&v))
        });
        self.store.read(|repo| {
            let mut spots: Vec<(Spot, f64, &'static str)> = Vec::new();
            let mut add = |spot: Spot, c: f64, why: &'static str| {
                if known.contains(&spot.field)
                    && crate::visibility::field_visible(actor, known, &spot.field)
                    && !spots.iter().any(|s: &(Spot, f64, &str)| s.0 == spot)
                {
                    spots.push((spot, c, why));
                }
            };
            // 1. feste Regel
            let rules = parsed(repo.list_rules(ws)?);
            if let Some(r) = best_rule(&rules, title, text) {
                add(
                    Spot {
                        field: r.field_id.clone(),
                        topic: r.topic_id,
                    },
                    1.0,
                    "rule",
                );
            }
            // 2. ein vorhandenes Thema, dessen Name im Text steht; das längste zuerst
            let toks = tokens(&format!("{title}\n{text}"));
            let mut named: Vec<_> = repo
                .list_topics(ws)?
                .into_iter()
                .filter(|t| mentions(&toks, &t.name))
                .collect();
            named.sort_by_key(|t| std::cmp::Reverse(t.name.chars().count()));
            for (i, t) in named.into_iter().enumerate() {
                add(
                    Spot {
                        field: t.field_id,
                        topic: Some(t.id),
                    },
                    if i == 0 { 0.9 } else { 0.8 },
                    "topic",
                );
            }
            // 3. ähnliche, schon zugeordnete Einträge
            if let Some(v) = &qvec {
                let mut best: HashMap<(String, Id), f64> = HashMap::new();
                for h in repo.nearest_chunks_at(ws, v, NEIGHBORS, Some(now()))? {
                    let sim = similarity_from_l2(h.distance);
                    if sim >= MIN_NEIGHBOR_SIMILARITY {
                        let e = best
                            .entry((h.kind.as_str().to_owned(), h.id))
                            .or_insert(0.0);
                        *e = e.max(sim);
                    }
                }
                let mut votes: Vec<(Spot, f64, f64)> = Vec::new(); // Ziel, Summe, Bester
                let mut all = 0.0;
                for ((kind, id), sim) in best {
                    let Some((topic, field, _)) = repo.placement_of(&kind, id)? else {
                        continue;
                    };
                    let field = match (&field, topic) {
                        (Some(f), _) => f.clone(),
                        (None, Some(t)) => match repo.topic_field_of(ws, t)? {
                            Some(f) => f,
                            None => continue,
                        },
                        _ => continue,
                    };
                    let spot = Spot { field, topic };
                    all += sim;
                    match votes.iter_mut().find(|v| v.0 == spot) {
                        Some(v) => {
                            v.1 += sim;
                            v.2 = v.2.max(sim);
                        }
                        None => votes.push((spot, sim, sim)),
                    }
                }
                votes.sort_by(|a, b| b.1.total_cmp(&a.1));
                for (spot, sum, top) in votes {
                    add(spot, (sum / all) * top, "embedding");
                }
            }
            Ok(spots)
        })
    }

    /// Ordnet Einträge zu (alle oder keiner). Jede Änderung erhöht `version` und erzeugt
    /// Revision und Audit; der Ordnerpfad bleibt.
    pub fn assign_entries(&self, actor: &Actor, req: AssignRequest) -> Result<AssignResponse> {
        if req.items.is_empty() || req.items.len() > MAX_ASSIGN_ITEMS {
            return Err(invalid("items", "1 to 200 entries"));
        }
        let known = self.known_fields(actor)?;
        let ws = actor.workspace_id();
        let origin = if actor.source == Source::Agent {
            "agent"
        } else {
            "user"
        };
        let hidden = self.hidden(actor)?;
        let done = self.notify(self.store.write(|repo| {
            // Erst alles prüfen, dann ändern. Unsichtbare Einträge gibt es für Agenten nicht.
            let mut conflicts = Vec::new();
            for item in &req.items {
                let kind_name = if item.kind == EntryKind::Note {
                    "note"
                } else {
                    "knowledge"
                };
                if hidden.as_ref().is_some_and(|h| h.entry(kind_name, item.id)) {
                    return Err(Error::NotFound);
                }
                let scope = match item.kind {
                    EntryKind::Note => Scope::NotesWrite,
                    EntryKind::Knowledge => Scope::KnowledgeWrite,
                };
                crate::require(actor, scope)?;
                let kind = if item.kind == EntryKind::Note {
                    "note"
                } else {
                    "knowledge"
                };
                let current = current_version(repo, ws, kind, item.id)?.ok_or(Error::NotFound)?;
                if item.version.is_some_and(|v| v != current) {
                    conflicts.push(ConflictItem {
                        kind: kind.into(),
                        id: item.id,
                        current_version: current,
                    });
                }
                if item.target.is_none() && req.target.is_none() {
                    return Err(invalid(
                        "target",
                        "give `target` for the request or for each entry",
                    ));
                }
            }
            // Gesperrte Einträge: alle oder keiner (423), vor dem Versionsvergleich.
            let all: Vec<_> = req.items.iter().map(|i| (i.kind, i.id)).collect();
            ensure_unlocked(repo, actor, &all)?;
            if !conflicts.is_empty() {
                return Err(Error::Conflicts(conflicts));
            }
            let mut resolved: Vec<(Option<Target>, Option<Resolved>)> = Vec::new();
            let ts = now();
            let (mut undo_items, mut ids) = (Vec::new(), Vec::new());
            for item in &req.items {
                let kind = if item.kind == EntryKind::Note {
                    "note"
                } else {
                    "knowledge"
                };
                let target = item.target.clone().or_else(|| req.target.clone()).flatten();
                let want = match &target {
                    None => None,
                    Some(t) => Some(match resolved.iter().find(|(k, _)| k.as_ref() == Some(t)) {
                        Some((_, Some(r))) => r.clone(),
                        _ => {
                            let r = topics::resolve(repo, actor, t, &known)?;
                            resolved.push((Some(t.clone()), Some(r.clone())));
                            r
                        }
                    }),
                };
                let before = repo.placement_of(kind, item.id)?;
                let before_target =
                    before
                        .as_ref()
                        .and_then(|(topic, field, _)| match (topic, field) {
                            (Some(t), _) => Some(Target {
                                topic: Some(*t),
                                field: None,
                                new_topic: None,
                            }),
                            (None, Some(f)) => Some(Target {
                                topic: None,
                                field: Some(f.clone()),
                                new_topic: None,
                            }),
                            _ => None,
                        });
                let same = match (&want, &before) {
                    (None, None) => true,
                    (Some(w), Some((t, f, _))) => {
                        *t == w.topic
                            && (w.topic.is_some() || f.as_deref() == Some(w.field.as_str()))
                    }
                    _ => false,
                };
                let mut version = current_version(repo, ws, kind, item.id)?.unwrap_or(1);
                if !same {
                    match &want {
                        Some(w) => {
                            let t = (w.topic, w.topic.is_none().then_some(w.field.as_str()));
                            repo.set_placement(ws, kind, item.id, t, origin, None, ts)?;
                        }
                        None => repo.clear_placement(kind, item.id)?,
                    }
                    version = repo
                        .bump_entry_version(ws, kind, item.id)?
                        .ok_or(Error::NotFound)?;
                    snapshot(repo, actor, item.kind, item.id, version, ts)?;
                }
                undo_items.push(AssignItem {
                    kind: item.kind,
                    id: item.id,
                    version: Some(version),
                    target: Some(before_target),
                });
                ids.push((kind.to_owned(), item.id));
            }
            Ok((undo_items, ids))
        }))?;
        let (undo_items, ids) = done;
        let found = self.summaries_of(actor, &ids, &known, false)?;
        let items = ids
            .iter()
            .filter_map(|(k, id)| {
                found
                    .get(&(
                        if k == "note" {
                            EntryKind::Note
                        } else {
                            EntryKind::Knowledge
                        },
                        *id,
                    ))
                    .cloned()
            })
            .collect();
        Ok(AssignResponse {
            items,
            undo: AssignRequest {
                items: undo_items,
                target: None,
            },
            rule_offer: None,
        })
    }
}

fn current_version(repo: &Repo<'_>, ws: Id, kind: &str, id: Id) -> Result<Option<i64>> {
    Ok(match kind {
        "note" => repo
            .get_note(ws, id)?
            .filter(|n| n.deleted_at.is_none())
            .map(|n| n.version),
        _ => repo
            .get_knowledge(ws, id)?
            .filter(|k| k.deleted_at.is_none())
            .map(|k| k.version),
    })
}

/// Revision (Snapshot nach der Änderung) und Audit für eine Zuordnung.
fn snapshot(
    repo: &Repo<'_>,
    actor: &Actor,
    kind: EntryKind,
    id: Id,
    version: i64,
    ts: i64,
) -> Result<()> {
    let ws = actor.workspace_id();
    match kind {
        EntryKind::Note => {
            let n = repo.get_note(ws, id)?.ok_or(Error::NotFound)?;
            record(repo, actor, EntityKind::Note, id, version, &n, "assign", ts)
        }
        EntryKind::Knowledge => {
            let k = repo.get_knowledge(ws, id)?.ok_or(Error::NotFound)?;
            record(
                repo,
                actor,
                EntityKind::Knowledge,
                id,
                version,
                &k,
                "assign",
                ts,
            )
        }
    }
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewEntry {
    /// Vom Client erzeugt (Offline-Warteschlange); schon vergeben ist 409.
    pub id: Option<Id>,
    /// Fehlt er, ist es die erste Zeile des Texts.
    pub title: Option<String>,
    pub text: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Ausdrückliches Ziel; ohne es entscheidet der Server (Regel, Thema, Ähnlichkeit).
    pub target: Option<Target>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntryCreated {
    #[serde(flatten)]
    pub entry: EntrySummary,
    /// Für „Lieber …“ nach dem Speichern.
    pub alternatives: Vec<Suggestion>,
}

impl Service {
    /// Legt eine Notiz an und ordnet sie ein. Gespeichert wird immer; ohne Hinweis bleibt sie
    /// nicht zugeordnet. Der Ordnerpfad folgt dem Ziel (`<Feld>/<Thema>/<Titel>.md`).
    pub fn save_entry(&self, actor: &Actor, input: NewEntry) -> Result<EntryCreated> {
        crate::require(actor, Scope::NotesWrite)?;
        let ws = actor.workspace_id();
        let fields = self.list_fields(actor)?.fields;
        let known: Vec<String> = fields.iter().map(|f| f.id.clone()).collect();
        let title = input
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| headline(&input.text));
        if let Some(id) = input.id
            && self
                .store
                .read(|repo| Ok::<_, Error>(repo.get_note(ws, id)?.is_some()))?
        {
            return Err(Error::conflict(
                "an entry with this id already exists",
                None,
            ));
        }
        // Ziel bestimmen: ausdrücklich oder automatisch.
        let (wanted, origin, confidence, alternatives) = match &input.target {
            Some(t) => (Some(t.clone()), "user", None, Vec::new()),
            None => {
                let spots = self.ranked_spots(actor, &title, &input.text, &known)?;
                let mode = self.filing_mode(actor);
                let mut all = spots;
                let passes = all.first().is_some_and(|s| match mode.as_str() {
                    "ask" => s.2 == "rule",
                    "unsure" => s.2 != "embedding" || s.1 >= 0.9,
                    _ => s.1 >= AUTO_THRESHOLD,
                });
                let auto = passes.then(|| all.remove(0));
                let rest = all;
                let mut alts = Vec::new();
                let resolve_ref = |spot: &Spot, c: f64, why: &str| -> Result<Suggestion> {
                    self.store.read(|repo| {
                        let topic = match spot.topic {
                            Some(id) => repo
                                .get_entity(ws, id)?
                                .map(|e| TopicRef { id, name: e.name }),
                            None => None,
                        };
                        Ok(Suggestion {
                            field: spot.field.clone(),
                            topic,
                            confidence: round(c),
                            reason: why.into(),
                        })
                    })
                };
                match auto {
                    Some((spot, c, why)) => {
                        for (s, c2, w) in rest.iter().take(MAX_ALTERNATIVES) {
                            alts.push(resolve_ref(s, *c2, w)?);
                        }
                        let t = Target {
                            topic: spot.topic,
                            field: spot.topic.is_none().then(|| spot.field.clone()),
                            new_topic: None,
                        };
                        (
                            Some(t),
                            if why == "rule" { "rule" } else { "suggested" },
                            Some(c),
                            alts,
                        )
                    }
                    None => {
                        for (s, c2, w) in rest.iter().take(MAX_ALTERNATIVES) {
                            alts.push(resolve_ref(s, *c2, w)?);
                        }
                        (None, "", None, alts)
                    }
                }
            }
        };
        // Pfad: Feldname und Themenname, sonst Inbox.
        let path = match &wanted {
            None => None,
            Some(t) => self.store.read(|repo| {
                let (field, topic) = match (&t.topic, &t.field) {
                    (Some(id), _) => (
                        repo.topic_field_of(ws, *id)?,
                        repo.get_entity(ws, *id)?.map(|e| e.name),
                    ),
                    (None, f) => (f.clone(), t.new_topic.clone()),
                };
                let name =
                    field.and_then(|f| fields.iter().find(|x| x.id == f).map(|x| x.name.clone()));
                Ok::<_, Error>(name.map(|n| match topic {
                    Some(tp) => format!("{n}/{}/", tp.replace('/', "-")),
                    None => format!("{n}/"),
                }))
            })?,
        };
        let note = self.create_note(
            actor,
            NewNote {
                id: input.id,
                path,
                title,
                body_md: input.text,
                tags: input.tags,
                entities: Vec::new(),
                links: Vec::new(),
            },
        )?;
        if let Some(t) = &wanted {
            let user_origin = actor.source == Source::Agent && origin == "user";
            let origin = if user_origin { "agent" } else { origin };
            self.notify(self.store.write(|repo| {
                let r = topics::resolve(repo, actor, t, &known)?;
                let ts = now();
                let spot = (r.topic, r.topic.is_none().then_some(r.field.as_str()));
                repo.set_placement(ws, "note", note.id, spot, origin, confidence, ts)?;
                if matches!(origin, "user" | "agent") {
                    // Die Notiz entstand mit diesem Ziel: eine Version, kein zweiter Schritt.
                    return Ok(());
                }
                repo.insert_audit(
                    ws,
                    actor.client_id,
                    "placement.auto",
                    &format!("note:{}", note.id),
                    ts,
                )?;
                Ok(())
            }))?;
        }
        let found = self.summaries_of_own(actor, &[("note".into(), note.id)], &known)?;
        let entry = found
            .get(&(EntryKind::Note, note.id))
            .cloned()
            .ok_or(Error::NotFound)?;
        Ok(EntryCreated {
            entry,
            alternatives,
        })
    }
}
