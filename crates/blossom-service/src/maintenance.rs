//! Pflegebericht für Agent-Wissen und Entitäten (Spec §10, §14, ADR 0013).
//!
//! Wird bei Aufruf aus bestehenden `similar`-/Strukturkanten berechnet (kein
//! Hintergrund-Job, keine Neuberechnung von Embeddings).

use std::collections::{HashMap, HashSet};

use blossom_domain::{Actor, Entity, Id, Knowledge, KnowledgeDetail, Scope, now};
use blossom_store::Repo;
use serde::Serialize;

use crate::{
    MergeSuggestion, Result, Service,
    graph::{knowledge_detail, round3},
    require,
};

pub const MAINTENANCE_CAP: usize = 50;
const EXPIRED_WINDOW_MS: i64 = 90 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MaintenanceList<T> {
    pub items: Vec<T>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct DuplicatePair {
    pub a: Knowledge,
    pub b: Knowledge,
    pub similarity: f64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ConflictPair {
    pub a: Knowledge,
    pub b: Knowledge,
    pub similarity: f64,
    pub shared_entities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct MaintenanceReport {
    pub possible_duplicates: MaintenanceList<DuplicatePair>,
    pub possible_conflicts: MaintenanceList<ConflictPair>,
    pub expired: MaintenanceList<KnowledgeDetail>,
    pub orphan_entities: MaintenanceList<Entity>,
    pub merge_suggestions: MaintenanceList<MergeSuggestion>,
}

fn canonical_pair(a: Id, b: Id) -> (Id, Id) {
    if a <= b { (a, b) } else { (b, a) }
}

fn load_knowledge_cached(
    repo: &Repo<'_>,
    owner: Id,
    cache: &mut HashMap<Id, Knowledge>,
    id: Id,
) -> Result<Option<Knowledge>> {
    if let Some(k) = cache.get(&id) {
        return Ok(Some(k.clone()));
    }
    let Some(k) = repo.get_knowledge(owner, id)? else {
        return Ok(None);
    };
    cache.insert(id, k.clone());
    Ok(Some(k))
}

impl Service {
    /// Berechnet den Pflegebericht auf Abruf für `actor.owner_id`.
    pub fn maintenance_report(&self, actor: &Actor) -> Result<MaintenanceReport> {
        require(actor, Scope::KnowledgeRead)?;
        let ts = now();
        let dup_threshold = self.similar().duplicate_threshold;
        let rel_threshold = self.similar().related_threshold;
        let min_weight = rel_threshold.min(dup_threshold);

        let (possible_duplicates, possible_conflicts, expired, orphan_entities) =
            self.store.read(|repo| {
                let edges = repo.valid_knowledge_similar_edges(actor.owner_id, min_weight, ts)?;
                let mut pairs: HashMap<(Id, Id), f64> = HashMap::new();
                for (src, dst, weight) in edges {
                    let key = canonical_pair(src, dst);
                    pairs
                        .entry(key)
                        .and_modify(|w| *w = w.max(weight))
                        .or_insert(weight);
                }

                let mut dup_raw: Vec<(Id, Id, f64)> = Vec::new();
                let mut conflict_cands: Vec<(Id, Id, f64)> = Vec::new();
                for ((a, b), sim) in pairs {
                    if sim >= dup_threshold {
                        dup_raw.push((a, b, sim));
                    } else if sim >= rel_threshold {
                        conflict_cands.push((a, b, sim));
                    }
                }

                let mut conflict_raw: Vec<(Id, Id, f64, Vec<String>)> = Vec::new();
                if !conflict_cands.is_empty() {
                    let supersedes_set: HashSet<(Id, Id)> = repo
                        .knowledge_supersedes_pairs(actor.owner_id)?
                        .into_iter()
                        .map(|(a, b)| canonical_pair(a, b))
                        .collect();

                    let mut mentions: HashMap<Id, Vec<(Id, String)>> = HashMap::new();
                    for (kid, eid, ename) in repo.knowledge_entity_mentions(actor.owner_id)? {
                        mentions.entry(kid).or_default().push((eid, ename));
                    }

                    for (a, b, sim) in conflict_cands {
                        if supersedes_set.contains(&(a, b)) {
                            continue;
                        }
                        let (Some(ma), Some(mb)) = (mentions.get(&a), mentions.get(&b)) else {
                            continue;
                        };
                        let mb_ids: HashSet<Id> = mb.iter().map(|(eid, _)| *eid).collect();
                        let mut shared: Vec<String> = ma
                            .iter()
                            .filter(|(eid, _)| mb_ids.contains(eid))
                            .map(|(_, name)| name.clone())
                            .collect();
                        if shared.is_empty() {
                            continue;
                        }
                        shared.sort();
                        shared.dedup();
                        conflict_raw.push((a, b, sim, shared));
                    }
                }

                dup_raw.sort_by(|x, y| {
                    y.2.total_cmp(&x.2)
                        .then_with(|| x.0.cmp(&y.0))
                        .then_with(|| x.1.cmp(&y.1))
                });
                let dup_total = dup_raw.len();
                dup_raw.truncate(MAINTENANCE_CAP);

                conflict_raw.sort_by(|x, y| {
                    y.2.total_cmp(&x.2)
                        .then_with(|| x.0.cmp(&y.0))
                        .then_with(|| x.1.cmp(&y.1))
                });
                let conflict_total = conflict_raw.len();
                conflict_raw.truncate(MAINTENANCE_CAP);

                let mut k_cache: HashMap<Id, Knowledge> = HashMap::new();
                let mut dup_items = Vec::with_capacity(dup_raw.len());
                for (a_id, b_id, sim) in dup_raw {
                    if let (Some(a), Some(b)) = (
                        load_knowledge_cached(repo, actor.owner_id, &mut k_cache, a_id)?,
                        load_knowledge_cached(repo, actor.owner_id, &mut k_cache, b_id)?,
                    ) {
                        dup_items.push(DuplicatePair {
                            a,
                            b,
                            similarity: round3(sim),
                        });
                    }
                }

                let mut conflict_items = Vec::with_capacity(conflict_raw.len());
                for (a_id, b_id, sim, shared_entities) in conflict_raw {
                    if let (Some(a), Some(b)) = (
                        load_knowledge_cached(repo, actor.owner_id, &mut k_cache, a_id)?,
                        load_knowledge_cached(repo, actor.owner_id, &mut k_cache, b_id)?,
                    ) {
                        conflict_items.push(ConflictPair {
                            a,
                            b,
                            similarity: round3(sim),
                            shared_entities,
                        });
                    }
                }

                let (expired_rows, expired_total) = repo.expired_knowledge(
                    actor.owner_id,
                    ts,
                    ts - EXPIRED_WINDOW_MS,
                    MAINTENANCE_CAP,
                )?;
                let mut expired_items = Vec::with_capacity(expired_rows.len());
                for k in expired_rows {
                    expired_items.push(knowledge_detail(repo, actor.owner_id, k)?);
                }

                let (orphan_items, orphan_total) =
                    repo.orphan_entities(actor.owner_id, MAINTENANCE_CAP)?;

                Ok::<_, crate::Error>((
                    MaintenanceList {
                        items: dup_items,
                        total: dup_total,
                    },
                    MaintenanceList {
                        items: conflict_items,
                        total: conflict_total,
                    },
                    MaintenanceList {
                        items: expired_items,
                        total: expired_total,
                    },
                    MaintenanceList {
                        items: orphan_items,
                        total: orphan_total,
                    },
                ))
            })?;

        // Eingeschränkte Agenten sehen Treffer in unsichtbaren Feldern nicht.
        let mut possible_duplicates = possible_duplicates;
        let mut possible_conflicts = possible_conflicts;
        let mut expired = expired;
        let mut orphan_entities = orphan_entities;
        if let Some(hid) = self.hidden(actor)? {
            fn drop_hidden<T>(
                list: &mut MaintenanceList<T>,
                hid: &crate::visibility::Hidden,
                ids: impl Fn(&T) -> Vec<Id>,
            ) {
                let before = list.items.len();
                list.items.retain(|x| {
                    !ids(x)
                        .iter()
                        .any(|i| hid.node(blossom_domain::NodeKind::Knowledge, *i))
                });
                list.total = list.total.saturating_sub(before - list.items.len());
            }
            drop_hidden(&mut possible_duplicates, &hid, |p| vec![p.a.id, p.b.id]);
            drop_hidden(&mut possible_conflicts, &hid, |p| vec![p.a.id, p.b.id]);
            drop_hidden(&mut expired, &hid, |k| vec![k.knowledge.id]);
            // Leere Themen in unsichtbaren Feldern gibt es für den Agenten nicht.
            let before = orphan_entities.items.len();
            orphan_entities.items.retain(|e| !hid.topic(e.id));
            orphan_entities.total = orphan_entities
                .total
                .saturating_sub(before - orphan_entities.items.len());
        }

        let mut merge_items = self.compute_entity_suggestions(actor, None)?;
        let merge_total = merge_items.len();
        merge_items.truncate(MAINTENANCE_CAP);

        Ok(MaintenanceReport {
            possible_duplicates,
            possible_conflicts,
            expired,
            orphan_entities,
            merge_suggestions: MaintenanceList {
                items: merge_items,
                total: merge_total,
            },
        })
    }
}
