use blossom_domain::{
    Actor, AddedKnowledge, Edge, Id, Knowledge, KnowledgeDetail, KnowledgeKind, KnowledgePatch,
    NewKnowledge, NodeKind, REL_SUPERSEDES, Right, Scope, ValidationError, now,
};
use blossom_store::{EntityKind, KnowledgeFilter, Repo};
use serde::Deserialize;

use crate::{
    Error, Result, Revision, Service,
    audit::record,
    clamp_limit,
    error::check_version,
    graph::{audit_edge, index_knowledge, knowledge_detail, origin, set_mentions},
    neu::EntryKind as EntryRef,
    require, require_right,
    rights::ensure_unlocked,
};

const RELATED_HINT: &str = "Falls einer davon durch den neuen Fakt nicht mehr stimmt, ruf \
    `update_knowledge(id, {valid_to})` auf oder lege den Fakt künftig gleich mit `supersedes` an.";

struct InsertedKnowledge {
    knowledge: Knowledge,
    entities: Vec<(Id, String)>,
    inserted: bool,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct KnowledgeQuery {
    pub kind: Option<KnowledgeKind>,
    pub scope: Option<String>,
    #[serde(default)]
    pub include_deleted: bool,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

fn clean(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

impl Service {
    /// Legt Agent-Wissen an. Gibt es schon einen fast gleichen Eintrag (gleicher Text
    /// oder, mit Modell, Embedding-Ähnlichkeit ab der Schwelle), kommt dieser mit
    /// `duplicate` zurück und nichts wird angelegt, außer bei `allow_duplicate` oder `supersedes`.
    pub fn add_knowledge(&self, actor: &Actor, input: NewKnowledge) -> Result<AddedKnowledge> {
        require(actor, Scope::KnowledgeWrite)?;
        let ts = now();
        let candidate = Knowledge {
            id: input.id.unwrap_or_default(),
            content: input.content.trim().to_owned(),
            kind: input.kind,
            scope: clean(input.scope.clone()),
            confidence: input.confidence,
            source_ref: clean(input.source_ref.clone()),
            created_by: actor.client_id,
            created_at: ts,
            updated_at: ts,
            valid_from: input.valid_from,
            valid_to: input.valid_to,
            deleted_at: None,
            version: 1,
        };
        candidate.validate()?;

        if let Some(id) = input.id
            && let Some(existing) = self
                .store
                .read(|repo| repo.get_knowledge(actor.owner_id, id))?
        {
            return Ok(AddedKnowledge {
                knowledge: existing,
                duplicate: None,
                related: Vec::new(),
                hint: None,
            });
        }

        if let Some(old_id) = input.supersedes {
            if input.id == Some(old_id) {
                return Err(ValidationError::new("supersedes", "cannot supersede itself").into());
            }
            self.store
                .read(|repo| validate_supersedes_target(repo, actor.owner_id, old_id, ts))?;
        }

        if !input.allow_duplicate
            && input.supersedes.is_none()
            && let Some((knowledge, duplicate)) =
                self.find_duplicate_knowledge(actor, &candidate.content)?
        {
            return Ok(AddedKnowledge {
                knowledge,
                duplicate: Some(duplicate),
                related: Vec::new(),
                hint: None,
            });
        }

        let InsertedKnowledge {
            knowledge,
            entities: resolved_entities,
            inserted,
        } = self.insert_knowledge(actor, candidate, &input, ts)?;
        let related = if inserted && !resolved_entities.is_empty() {
            self.find_related_knowledge(
                actor,
                knowledge.id,
                input.supersedes,
                &knowledge.content,
                &resolved_entities,
                ts,
            )?
        } else {
            Vec::new()
        };
        let hint = (!related.is_empty()).then(|| RELATED_HINT.to_owned());
        Ok(AddedKnowledge {
            knowledge,
            duplicate: None,
            related,
            hint,
        })
    }

    fn insert_knowledge(
        &self,
        actor: &Actor,
        k: Knowledge,
        input: &NewKnowledge,
        ts: i64,
    ) -> Result<InsertedKnowledge> {
        self.notify(self.store.write(|repo| {
            if let Some(existing) = repo.get_knowledge(actor.owner_id, k.id)? {
                return Ok(InsertedKnowledge {
                    knowledge: existing,
                    entities: Vec::new(),
                    inserted: false,
                });
            }
            let old = if let Some(old_id) = input.supersedes {
                ensure_unlocked(repo, actor, &[(EntryRef::Knowledge, old_id)])?;
                Some(validate_supersedes_target(
                    repo,
                    actor.owner_id,
                    old_id,
                    ts,
                )?)
            } else {
                None
            };
            repo.insert_knowledge(actor.owner_id, &k).map_err(|e| {
                if e.is_constraint() {
                    Error::conflict("an entry with this id already exists", None)
                } else {
                    e.into()
                }
            })?;
            record(
                repo,
                actor,
                EntityKind::Knowledge,
                k.id,
                1,
                &k,
                "create",
                ts,
            )?;
            index_knowledge(repo, actor.owner_id, &k)?;
            let entities =
                set_mentions(repo, actor, NodeKind::Knowledge, k.id, &input.entities, ts)?;
            if let Some(mut old) = old {
                old.valid_to = Some(ts);
                old.version += 1;
                old.updated_at = ts;
                repo.update_knowledge(actor.owner_id, &old)?;
                record(
                    repo,
                    actor,
                    EntityKind::Knowledge,
                    old.id,
                    old.version,
                    &old,
                    "supersede",
                    ts,
                )?;
                let edge = Edge {
                    id: Id::new(),
                    src_kind: NodeKind::Knowledge,
                    src_id: k.id,
                    dst_kind: NodeKind::Knowledge,
                    dst_id: old.id,
                    relation: REL_SUPERSEDES.into(),
                    weight: 1.0,
                    origin: origin(actor),
                    created_at: ts,
                };
                if repo.insert_edge(actor.owner_id, &edge)? {
                    audit_edge(repo, actor, &edge, ts)?;
                }
            }
            Ok(InsertedKnowledge {
                knowledge: k,
                entities,
                inserted: true,
            })
        }))
    }

    pub fn get_knowledge(&self, actor: &Actor, id: Id) -> Result<KnowledgeDetail> {
        require(actor, Scope::KnowledgeRead)?;
        crate::visibility::ensure_visible(&self.hidden(actor)?, "knowledge", id)?;
        self.store.read(|repo| {
            let k = repo
                .get_knowledge(actor.owner_id, id)?
                .ok_or(Error::NotFound)?;
            knowledge_detail(repo, actor.owner_id, k)
        })
    }

    pub fn list_knowledge(
        &self,
        actor: &Actor,
        q: &KnowledgeQuery,
    ) -> Result<Vec<KnowledgeDetail>> {
        require(actor, Scope::KnowledgeRead)?;
        let filter = KnowledgeFilter {
            kind: q.kind,
            scope: clean(q.scope.clone()),
            include_deleted: q.include_deleted,
            limit: clamp_limit(q.limit),
            offset: q.offset.unwrap_or(0),
        };
        let hidden = self.hidden(actor)?;
        self.store.read(|repo| {
            repo.list_knowledge(actor.owner_id, &filter)?
                .into_iter()
                .filter(|k| !hidden.as_ref().is_some_and(|h| h.entry("knowledge", k.id)))
                .map(|k| knowledge_detail(repo, actor.owner_id, k))
                .collect()
        })
    }

    pub fn update_knowledge(&self, actor: &Actor, id: Id, p: KnowledgePatch) -> Result<Knowledge> {
        require(actor, Scope::KnowledgeWrite)?;
        self.mutate_knowledge(actor, id, p.version, "update", |repo, k| {
            if k.deleted_at.is_some() {
                return Err(Error::conflict(
                    "entry is forgotten; restore it first",
                    Some(k.version),
                ));
            }
            if let Some(c) = p.content {
                k.content = c.trim().to_owned();
            }
            if let Some(kind) = p.kind {
                k.kind = kind;
            }
            if let Some(scope) = p.scope {
                k.scope = clean(scope);
            }
            if let Some(c) = p.confidence {
                k.confidence = c;
            }
            if let Some(s) = p.source_ref {
                k.source_ref = clean(s);
            }
            if let Some(v) = p.valid_from {
                k.valid_from = v;
            }
            if let Some(v) = p.valid_to {
                k.valid_to = v;
            }
            if let Some(entities) = &p.entities {
                set_mentions(repo, actor, NodeKind::Knowledge, k.id, entities, now())?;
            }
            Ok(())
        })
    }

    /// Soft-Delete (Spec §9 `forget_knowledge`).
    pub fn forget_knowledge(
        &self,
        actor: &Actor,
        id: Id,
        version: Option<i64>,
    ) -> Result<Knowledge> {
        require(actor, Scope::KnowledgeWrite)?;
        require_right(actor, Right::Delete)?;
        let current = self.get_knowledge(actor, id)?.knowledge;
        if current.deleted_at.is_some() {
            return Ok(current);
        }
        self.mutate_knowledge(actor, id, version, "forget", |_, k| {
            k.deleted_at = Some(now());
            Ok(())
        })
    }

    pub fn knowledge_revisions(&self, actor: &Actor, id: Id) -> Result<Vec<Revision<Knowledge>>> {
        require(actor, Scope::KnowledgeRead)?;
        crate::visibility::ensure_visible(&self.hidden(actor)?, "knowledge", id)?;
        self.store.read(|repo| {
            if repo.get_knowledge(actor.owner_id, id)?.is_none() {
                return Err(Error::NotFound);
            }
            let viewer = crate::neu::reader(repo, actor)?;
            repo.list_revisions(actor.owner_id, EntityKind::Knowledge, id)?
                .into_iter()
                .map(|r| {
                    let author = match r.client_id {
                        Some(c) => repo
                            .client_author(c, viewer)?
                            .map(|(kind, name)| crate::entries::Author { kind, name }),
                        None => None,
                    };
                    Ok(Revision {
                        version: r.version,
                        client_id: r.client_id,
                        author,
                        ts: r.ts,
                        snapshot: serde_json::from_str(&r.snapshot).map_err(Error::internal)?,
                    })
                })
                .collect()
        })
    }

    pub fn restore_knowledge(
        &self,
        actor: &Actor,
        id: Id,
        to_version: i64,
        version: Option<i64>,
    ) -> Result<Knowledge> {
        require(actor, Scope::KnowledgeWrite)?;
        let old: Knowledge = self
            .store
            .read(|repo| repo.get_revision(actor.owner_id, EntityKind::Knowledge, id, to_version))?
            .map(|r| serde_json::from_str(&r.snapshot).map_err(Error::internal))
            .transpose()?
            .ok_or(Error::NotFound)?;
        self.mutate_knowledge(actor, id, version, "restore", |_, k| {
            k.content = old.content;
            k.kind = old.kind;
            k.scope = old.scope;
            k.confidence = old.confidence;
            k.source_ref = old.source_ref;
            k.valid_from = old.valid_from;
            k.valid_to = old.valid_to;
            k.deleted_at = old.deleted_at;
            Ok(())
        })
    }

    fn mutate_knowledge(
        &self,
        actor: &Actor,
        id: Id,
        expected: Option<i64>,
        action: &str,
        change: impl FnOnce(&Repo<'_>, &mut Knowledge) -> Result<()>,
    ) -> Result<Knowledge> {
        let hidden = self.hidden(actor)?;
        self.notify(self.store.write(|repo| {
            crate::visibility::ensure_visible(&hidden, "knowledge", id)?;
            let mut k = repo
                .get_knowledge(actor.owner_id, id)?
                .ok_or(Error::NotFound)?;
            ensure_unlocked(repo, actor, &[(EntryRef::Knowledge, id)])?;
            check_version(expected, k.version)?;
            let before = k.clone();
            change(repo, &mut k)?;
            if k == before {
                return Ok(k);
            }
            k.validate()?;
            let ts = now();
            k.version += 1;
            k.updated_at = ts;
            repo.update_knowledge(actor.owner_id, &k)?;
            index_knowledge(repo, actor.owner_id, &k)?;
            record(
                repo,
                actor,
                EntityKind::Knowledge,
                id,
                k.version,
                &k,
                action,
                ts,
            )?;
            Ok(k)
        }))
    }
}

fn validate_supersedes_target(
    repo: &Repo<'_>,
    owner: Id,
    old_id: Id,
    ts: i64,
) -> Result<Knowledge> {
    let old = repo
        .get_knowledge(owner, old_id)?
        .filter(|k| k.deleted_at.is_none())
        .ok_or(Error::NotFound)?;
    if old.is_expired_at(ts) {
        return Err(Error::conflict(
            "superseded entry is already expired",
            Some(old.version),
        ));
    }
    if old.valid_from.is_some_and(|f| f > ts) {
        return Err(Error::conflict(
            "superseded entry is not yet valid",
            Some(old.version),
        ));
    }
    Ok(old)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MetricsConfig, Store};
    use blossom_domain::{EntityRef, Source};

    #[test]
    fn related_records_metric_with_name_related() {
        let svc = Service::new(Store::open_in_memory().unwrap())
            .with_metrics(MetricsConfig::default(), |_| {});
        let owner = svc.ensure_owner("jakob@example.com").unwrap();
        let actor = Actor {
            owner_id: owner,
            client_id: None,
            source: Source::Agent,
            scopes: vec![Scope::KnowledgeRead, Scope::KnowledgeWrite],
            rights: Default::default(),
        };
        let ent = vec![EntityRef {
            name: "Blossom".into(),
            entity_type: None,
        }];
        svc.add_knowledge(
            &actor,
            NewKnowledge {
                content: "Blossom nutzt Port 8080.".into(),
                entities: ent.clone(),
                ..NewKnowledge::default()
            },
        )
        .unwrap();
        let added = svc
            .add_knowledge(
                &actor,
                NewKnowledge {
                    content: "Blossom nutzt Port 9090.".into(),
                    entities: ent,
                    ..NewKnowledge::default()
                },
            )
            .unwrap();
        assert_eq!(added.related.len(), 1);
        svc.flush_metrics().unwrap();

        let rows = svc.store.read(|repo| repo.metrics_since(owner, 0)).unwrap();
        let rel = rows
            .iter()
            .rfind(|r| r.name == "related")
            .expect("related metric");
        assert_eq!(rel.kind, "related");
        assert_eq!(rel.hits, Some(1));
        assert_eq!(rel.extra, Some(0));
    }
}
