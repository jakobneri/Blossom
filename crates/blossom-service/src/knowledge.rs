use blossom_domain::{
    Actor, AddedKnowledge, Id, Knowledge, KnowledgeKind, KnowledgePatch, NewKnowledge, NodeKind,
    Scope, now,
};
use blossom_store::{EntityKind, KnowledgeFilter, Repo};
use serde::Deserialize;

use crate::{
    Error, Result, Revision, Service,
    audit::record,
    clamp_limit,
    error::check_version,
    graph::{index_knowledge, set_mentions},
    require,
};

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
    /// `duplicate` zurück und nichts wird angelegt, außer bei `allow_duplicate`.
    pub fn add_knowledge(&self, actor: &Actor, input: NewKnowledge) -> Result<AddedKnowledge> {
        require(actor, Scope::KnowledgeWrite)?;
        if !input.allow_duplicate {
            let known_id = match input.id {
                Some(id) => self
                    .store
                    .read(|repo| repo.get_knowledge(actor.owner_id, id))?
                    .is_some(),
                None => false,
            };
            if !known_id
                && let Some((knowledge, duplicate)) =
                    self.find_duplicate_knowledge(actor, input.content.trim())?
            {
                return Ok(AddedKnowledge {
                    knowledge,
                    duplicate: Some(duplicate),
                });
            }
        }
        self.insert_knowledge(actor, input)
            .map(|knowledge| AddedKnowledge {
                knowledge,
                duplicate: None,
            })
    }

    fn insert_knowledge(&self, actor: &Actor, input: NewKnowledge) -> Result<Knowledge> {
        let ts = now();
        let k = Knowledge {
            id: input.id.unwrap_or_default(),
            content: input.content.trim().to_owned(),
            kind: input.kind,
            scope: clean(input.scope),
            confidence: input.confidence,
            source_ref: clean(input.source_ref),
            created_by: actor.client_id,
            created_at: ts,
            updated_at: ts,
            valid_from: input.valid_from,
            valid_to: input.valid_to,
            deleted_at: None,
            version: 1,
        };
        k.validate()?;
        self.notify(self.store.write(|repo| {
            if let Some(existing) = repo.get_knowledge(actor.owner_id, k.id)? {
                return Ok(existing);
            }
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
            set_mentions(repo, actor, NodeKind::Knowledge, k.id, &input.entities, ts)?;
            Ok(k)
        }))
    }

    pub fn get_knowledge(&self, actor: &Actor, id: Id) -> Result<Knowledge> {
        require(actor, Scope::KnowledgeRead)?;
        self.store
            .read(|repo| repo.get_knowledge(actor.owner_id, id))?
            .ok_or(Error::NotFound)
    }

    pub fn list_knowledge(&self, actor: &Actor, q: &KnowledgeQuery) -> Result<Vec<Knowledge>> {
        require(actor, Scope::KnowledgeRead)?;
        let filter = KnowledgeFilter {
            kind: q.kind,
            scope: clean(q.scope.clone()),
            include_deleted: q.include_deleted,
            limit: clamp_limit(q.limit),
            offset: q.offset.unwrap_or(0),
        };
        Ok(self
            .store
            .read(|repo| repo.list_knowledge(actor.owner_id, &filter))?)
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
        let current = self.get_knowledge(actor, id)?;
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
        self.store.read(|repo| {
            if repo.get_knowledge(actor.owner_id, id)?.is_none() {
                return Err(Error::NotFound);
            }
            repo.list_revisions(actor.owner_id, EntityKind::Knowledge, id)?
                .into_iter()
                .map(|r| {
                    Ok(Revision {
                        version: r.version,
                        client_id: r.client_id,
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
        self.notify(self.store.write(|repo| {
            let mut k = repo
                .get_knowledge(actor.owner_id, id)?
                .ok_or(Error::NotFound)?;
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
