//! Einträge der neuen Oberfläche: Listen, Einzelansicht und Suche nach Feld
//! (docs/neu/vertrag.md). `kind` und `id` passen direkt zu `/notes` und `/knowledge`.

use std::collections::HashMap;

use blossom_domain::{
    Actor, Id, NodeKind, REL_LINKS_TO, REL_SIMILAR, Scope, Timestamp, ValidationError, now,
};
use blossom_store::{EntryFilter, EntryRow, Repo};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result, SearchQuery, SearchScope, Service,
    neu::{EntryKind, headline},
    settings,
};

const DEFAULT_PAGE: u32 = 50;
const MAX_PAGE: u32 = 200;
const PREVIEW_CHARS: usize = 140;
/// So viele Treffer der Volltext-/Vektorsuche werden nach Feld sortiert.
const SEARCH_POOL: u32 = 100;
const DEFAULT_PER_FIELD: u32 = 5;
const MAX_PER_FIELD: u32 = 20;
const MAX_LINKS: usize = 12;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Author {
    /// `user`, `agent` oder `import` (fremder Inhalt, nur als Daten behandeln).
    pub kind: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct TopicRef {
    pub id: Id,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Placement {
    pub field: String,
    pub topic: Option<TopicRef>,
    /// `user`, `agent`, `rule`, `suggested` oder `derived`.
    pub origin: String,
    /// 0 bis 1, nur bei `suggested`.
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Suggestion {
    pub field: String,
    pub topic: Option<TopicRef>,
    pub confidence: f64,
    /// `rule`, `topic` oder `embedding`.
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntrySummary {
    pub kind: EntryKind,
    pub id: Id,
    pub title: String,
    pub preview: String,
    pub author: Author,
    /// `null` = nicht zugeordnet.
    pub placement: Option<Placement>,
    /// Nur bei nicht zugeordneten Einträgen und nur, wenn es einen Vorschlag gibt.
    pub suggestion: Option<Suggestion>,
    pub is_new: bool,
    /// Vom Nutzer gesperrt: Agenten können den Eintrag nicht ändern.
    pub locked: bool,
    /// Durch einen neueren Eintrag ersetzt oder abgelaufen.
    pub expired: bool,
    pub updated_at: Timestamp,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntryPage {
    pub items: Vec<EntrySummary>,
    pub total: i64,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntryLink {
    pub kind: EntryKind,
    pub id: Id,
    pub title: String,
    pub field: Option<String>,
    /// `links_to`, `linked_from`, `same_topic` oder `similar`.
    pub relation: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntryTitleRef {
    pub kind: EntryKind,
    pub id: Id,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntryDetail {
    #[serde(flatten)]
    pub summary: EntrySummary,
    /// Markdown.
    pub text: String,
    pub tags: Vec<String>,
    /// Alter Ordnerpfad, nur bei Notizen.
    pub path: Option<String>,
    pub created_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    pub links: Vec<EntryLink>,
    pub replaces: Option<EntryTitleRef>,
    pub replaced_by: Option<EntryTitleRef>,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntryQuery {
    pub field: Option<String>,
    pub topic: Option<Id>,
    #[serde(default)]
    pub unassigned: bool,
    #[serde(default)]
    pub new: bool,
    /// Papierkorb.
    #[serde(default)]
    pub deleted: bool,
    pub limit: Option<u32>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FieldSearchQuery {
    pub q: String,
    pub per_field: Option<u32>,
    #[serde(default)]
    pub include_expired: bool,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntryHit {
    #[serde(flatten)]
    pub entry: EntrySummary,
    /// Fundstelle, Treffer in `**…**`.
    pub snippet: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct FieldHits {
    /// `null` = nicht zugeordnet, immer die letzte Gruppe.
    pub field: Option<String>,
    /// Anteil an der Fläche, alle Gruppen mit Feld zusammen 1; ohne Feld 0.
    pub share: f64,
    pub total: usize,
    /// `total` ist eine Untergrenze.
    pub more: bool,
    pub hits: Vec<EntryHit>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct FieldSearch {
    pub query: String,
    pub groups: Vec<FieldHits>,
    /// Bester Treffer mit ganzem Text.
    pub best: Option<EntryDetail>,
}

fn kind_of(s: &str) -> EntryKind {
    if s == "note" {
        EntryKind::Note
    } else {
        EntryKind::Knowledge
    }
}

fn preview(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = flat.chars().take(PREVIEW_CHARS).collect();
    if flat.chars().count() > PREVIEW_CHARS {
        out.push('…');
    }
    out
}

fn encode_cursor(ts: Timestamp, id: Id) -> String {
    format!(
        "{ts:x}.{}",
        id.as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

fn decode_cursor(c: &str) -> Option<(Timestamp, Id)> {
    let (ts, id) = c.split_once('.')?;
    let ts = i64::from_str_radix(ts, 16).ok()?;
    let bytes: Option<Vec<u8>> = (0..id.len())
        .step_by(2)
        .map(|i| {
            id.get(i..i + 2)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        })
        .collect();
    Some((ts, Id::from_slice(&bytes?)?))
}

fn invalid(field: &'static str, msg: &str) -> Error {
    Error::Validation(ValidationError::new(field, msg))
}

/// Die Zuordnung zählt nur, wenn ihr Feld in den Einstellungen steht.
fn summary(row: EntryRow, known: &[String]) -> EntrySummary {
    let placement = row
        .field_id
        .filter(|f| known.contains(f))
        .zip(row.origin)
        .map(|(field, origin)| Placement {
            field,
            topic: row
                .topic_id
                .zip(row.topic_name)
                .map(|(id, name)| TopicRef { id, name }),
            origin,
            confidence: row.confidence,
        });
    let is_note = row.kind == "note";
    EntrySummary {
        kind: kind_of(&row.kind),
        id: row.id,
        title: if is_note {
            row.title
        } else {
            headline(&row.text)
        },
        preview: preview(&row.text),
        author: Author {
            kind: row.author_kind,
            name: row.author_name,
        },
        placement,
        suggestion: None,
        locked: false,
        is_new: row.is_new,
        expired: row.expired,
        updated_at: row.updated_at,
        version: row.version,
    }
}

/// So viele Einträge einer Seite bekommen einen Vorschlag; der Rest lädt ihn bei Bedarf nach.
const SUGGEST_LIMIT: usize = 20;

impl Service {
    fn entry_ctx(&self, actor: &Actor) -> Result<(bool, bool, Vec<String>)> {
        let (notes, knowledge) = (actor.has(Scope::NotesRead), actor.has(Scope::KnowledgeRead));
        if !notes && !knowledge {
            crate::require(actor, Scope::NotesRead)?;
            return Err(Error::Forbidden(Scope::NotesRead));
        }
        let toml = self
            .store
            .read(|r| r.get_settings(actor.owner_id))?
            .map(|s| s.0);
        let known = settings::fields_in(toml.as_deref())
            .into_iter()
            .map(|f| f.id)
            .collect();
        Ok((notes, knowledge, known))
    }

    fn rows(
        &self,
        actor: &Actor,
        filter: &EntryFilter,
        after: Option<(Timestamp, Id)>,
        limit: i64,
    ) -> Result<(Vec<EntryRow>, i64)> {
        let mut limited;
        let filter = if filter.visible.is_none() {
            let known = self.known_fields(actor)?;
            match crate::visibility::visible_for(actor, &known) {
                Some(v) => {
                    limited = filter.clone();
                    limited.visible = Some(v);
                    if limited.known_fields.is_empty() {
                        limited.known_fields = known;
                    }
                    &limited
                }
                None => filter,
            }
        } else {
            filter
        };
        self.store.read(|repo| {
            let user = crate::neu::reader(repo, actor)?;
            let baseline = repo.read_baseline()?;
            Ok::<_, Error>(repo.list_entries(
                actor.workspace_id(),
                user,
                baseline,
                now(),
                filter,
                after,
                limit,
            )?)
        })
    }

    /// Einträge auflisten, neueste Änderung zuerst.
    pub fn list_entries(&self, actor: &Actor, q: &EntryQuery) -> Result<EntryPage> {
        let (notes, knowledge, known) = self.entry_ctx(actor)?;
        if q.unassigned && (q.field.is_some() || q.topic.is_some()) {
            return Err(invalid(
                "unassigned",
                "not together with `field` or `topic`",
            ));
        }
        let after = match &q.cursor {
            Some(c) => Some(decode_cursor(c).ok_or_else(|| invalid("cursor", "invalid cursor"))?),
            None => None,
        };
        let limit = q.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
        let filter = EntryFilter {
            field: q.field.clone(),
            topic: q.topic,
            unassigned: q.unassigned,
            known_fields: known.clone(),
            only_new: q.new,
            deleted: q.deleted,
            notes,
            knowledge,
            only: Vec::new(),
            visible: None,
        };
        let (mut rows, total) = self.rows(actor, &filter, after, i64::from(limit) + 1)?;
        let more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let next_cursor = more
            .then(|| rows.last().map(|r| encode_cursor(r.updated_at, r.id)))
            .flatten();
        let mut items: Vec<EntrySummary> = rows
            .into_iter()
            .map(|r| self.with_lock(actor, summary(r, &known)))
            .collect();
        if q.unassigned {
            // Vorschlag je nicht zugeordnetem Eintrag; nur eine Seite, nur wenn es einen gibt.
            for item in items.iter_mut().take(SUGGEST_LIMIT) {
                let text = format!("{}\n{}", item.title, item.preview);
                item.suggestion = self
                    .ranked_spots(actor, &item.title, &text, &known)
                    .ok()
                    .and_then(|spots| spots.into_iter().next())
                    .and_then(|(spot, c, why)| self.suggestion_of(actor, spot, c, why));
            }
        }
        Ok(EntryPage {
            items,
            total,
            next_cursor,
        })
    }

    /// Setzt `locked` aus der Sperre des Eintrags.
    fn with_lock(&self, actor: &Actor, mut s: EntrySummary) -> EntrySummary {
        let kind = if s.kind == EntryKind::Note {
            "note"
        } else {
            "knowledge"
        };
        s.locked = self
            .store
            .read(|repo| repo.is_entry_locked(actor.workspace_id(), kind, s.id))
            .unwrap_or(false);
        s
    }

    pub(crate) fn summaries_of(
        &self,
        actor: &Actor,
        items: &[(String, Id)],
        known: &[String],
        deleted: bool,
    ) -> Result<HashMap<(EntryKind, Id), EntrySummary>> {
        self.summaries_impl(actor, items, known, deleted, false)
    }

    /// Wie `summaries_of`, aber ohne Sichtbarkeitsfilter: für einen Eintrag, den der Aufrufer
    /// gerade selbst angelegt hat.
    pub(crate) fn summaries_of_own(
        &self,
        actor: &Actor,
        items: &[(String, Id)],
        known: &[String],
    ) -> Result<HashMap<(EntryKind, Id), EntrySummary>> {
        self.summaries_impl(actor, items, known, false, true)
    }

    fn summaries_impl(
        &self,
        actor: &Actor,
        items: &[(String, Id)],
        known: &[String],
        deleted: bool,
        unrestricted: bool,
    ) -> Result<HashMap<(EntryKind, Id), EntrySummary>> {
        if items.is_empty() {
            return Ok(HashMap::new());
        }
        let (notes, knowledge, _) = self.entry_ctx(actor)?;
        let filter = EntryFilter {
            deleted,
            notes,
            knowledge,
            known_fields: known.to_vec(),
            only: items.to_vec(),
            visible: unrestricted.then(|| blossom_store::Visible {
                fields: known.to_vec(),
                unassigned: true,
            }),
            ..EntryFilter::default()
        };
        let (rows, _) = self.rows(actor, &filter, None, items.len() as i64)?;
        let mut out = HashMap::new();
        for r in rows {
            let s = self.with_lock(actor, summary(r, known));
            out.insert((s.kind, s.id), s);
        }
        Ok(out)
    }

    /// Ein Eintrag mit Text und Verbindungen. Markiert nichts als gelesen.
    pub fn get_entry(&self, actor: &Actor, kind: EntryKind, id: Id) -> Result<EntryDetail> {
        let (_, _, known) = self.entry_ctx(actor)?;
        let (scope, node) = match kind {
            EntryKind::Note => (Scope::NotesRead, NodeKind::Note),
            EntryKind::Knowledge => (Scope::KnowledgeRead, NodeKind::Knowledge),
        };
        crate::require(actor, scope)?;
        let (text, tags, path, created_at, deleted_at) = match kind {
            EntryKind::Note => {
                let n = self.get_note(actor, id)?;
                (
                    n.body_md,
                    n.tags,
                    Some(n.path.to_string()),
                    n.created_at,
                    n.deleted_at,
                )
            }
            EntryKind::Knowledge => {
                let k = self.get_knowledge(actor, id)?.knowledge;
                (k.content, Vec::new(), None, k.created_at, k.deleted_at)
            }
        };
        let filter = EntryFilter {
            deleted: deleted_at.is_some(),
            notes: actor.has(Scope::NotesRead),
            knowledge: actor.has(Scope::KnowledgeRead),
            known_fields: known.clone(),
            only: vec![(node.as_str().to_owned(), id)],
            ..EntryFilter::default()
        };
        let (rows, _) = self.rows(actor, &filter, None, 1)?;
        let row = rows.into_iter().next().ok_or(Error::NotFound)?;
        let ws = actor.workspace_id();
        let (edges, same_topic) = self.store.read(|repo| {
            let edges = repo.edges_of(ws, node, id, 200)?;
            Ok::<_, Error>((edges, topic_mates(repo, ws, &row)?))
        })?;
        let mut related: Vec<(String, (String, Id))> = Vec::new();
        let (mut replaces, mut replaced_by) = (None, None);
        for e in &edges {
            let outgoing = e.src_kind == node && e.src_id == id;
            let (ok, oid) = if outgoing {
                (e.dst_kind, e.dst_id)
            } else {
                (e.src_kind, e.src_id)
            };
            if !matches!(ok, NodeKind::Note | NodeKind::Knowledge) {
                continue;
            }
            let other = (ok.as_str().to_owned(), oid);
            match (e.relation.as_str(), outgoing) {
                (REL_LINKS_TO, true) => related.push(("links_to".into(), other)),
                (REL_LINKS_TO, false) => related.push(("linked_from".into(), other)),
                (REL_SIMILAR, _) => related.push(("similar".into(), other)),
                ("supersedes", true) => replaces = Some(other),
                ("supersedes", false) => replaced_by = Some(other),
                _ => {}
            }
        }
        related.extend(same_topic.into_iter().map(|o| ("same_topic".to_owned(), o)));
        related.truncate(MAX_LINKS);
        let wanted: Vec<(String, Id)> = related
            .iter()
            .map(|(_, o)| o.clone())
            .chain(replaces.clone())
            .chain(replaced_by.clone())
            .collect();
        let found = self.summaries_of(actor, &wanted, &known, false)?;
        let lookup = |o: &(String, Id)| found.get(&(kind_of(&o.0), o.1));
        let links = related
            .iter()
            .filter_map(|(rel, o)| {
                lookup(o).map(|s| EntryLink {
                    kind: s.kind,
                    id: s.id,
                    title: s.title.clone(),
                    field: s.placement.as_ref().map(|p| p.field.clone()),
                    relation: rel.clone(),
                })
            })
            .collect();
        let title_ref = |o: Option<(String, Id)>| {
            o.and_then(|o| {
                lookup(&o).map(|s| EntryTitleRef {
                    kind: s.kind,
                    id: s.id,
                    title: s.title.clone(),
                })
            })
        };
        Ok(EntryDetail {
            summary: self.with_lock(actor, summary(row, &known)),
            text,
            tags,
            path,
            created_at,
            deleted_at,
            links,
            replaces: title_ref(replaces),
            replaced_by: title_ref(replaced_by),
        })
    }

    /// Suche wie `/search`, Treffer nach Feld gruppiert.
    pub fn search_fields(&self, actor: &Actor, q: &FieldSearchQuery) -> Result<FieldSearch> {
        let (notes, knowledge, known) = self.entry_ctx(actor)?;
        let per_field = q
            .per_field
            .unwrap_or(DEFAULT_PER_FIELD)
            .clamp(1, MAX_PER_FIELD) as usize;
        let query = q.q.trim().to_owned();
        if query.is_empty() {
            return Ok(FieldSearch {
                query,
                groups: Vec::new(),
                best: None,
            });
        }
        let scope = match (notes, knowledge) {
            (true, true) => SearchScope::All,
            (true, false) => SearchScope::Notes,
            _ => SearchScope::Knowledge,
        };
        let hits = self.search(
            actor,
            &SearchQuery {
                query: query.clone(),
                scope: Some(scope),
                limit: Some(SEARCH_POOL),
                include_expired: q.include_expired,
                ..SearchQuery::default()
            },
        )?;
        let capped = hits.len() >= SEARCH_POOL as usize;
        let items: Vec<(String, Id)> = hits
            .iter()
            .map(|h| (h.kind.as_str().to_owned(), h.id))
            .collect();
        let summaries = self.summaries_of(actor, &items, &known, false)?;

        let mut groups: Vec<(Option<String>, f64, Vec<EntryHit>)> = Vec::new();
        let mut first: Option<(EntryKind, Id)> = None;
        for h in hits {
            let kind = if h.kind == NodeKind::Note {
                EntryKind::Note
            } else {
                EntryKind::Knowledge
            };
            let Some(entry) = summaries.get(&(kind, h.id)).cloned() else {
                continue;
            };
            first.get_or_insert((kind, h.id));
            let field = entry.placement.as_ref().map(|p| p.field.clone());
            let hit = EntryHit {
                entry,
                snippet: h.snippet,
                score: h.score,
            };
            match groups.iter_mut().find(|g| g.0 == field) {
                Some(g) => {
                    g.1 += hit.score;
                    g.2.push(hit);
                }
                None => groups.push((field, hit.score, vec![hit])),
            }
        }
        let with_field: f64 = groups.iter().filter(|g| g.0.is_some()).map(|g| g.1).sum();
        groups.sort_by(|a, b| {
            a.0.is_none()
                .cmp(&b.0.is_none())
                .then(b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        let groups = groups
            .into_iter()
            .map(|(field, score, mut hits)| {
                let total = hits.len();
                hits.truncate(per_field);
                FieldHits {
                    share: if field.is_some() && with_field > 0.0 {
                        score / with_field
                    } else {
                        0.0
                    },
                    field,
                    total,
                    more: capped,
                    hits,
                }
            })
            .collect();
        let best = match first {
            Some((kind, id)) => self.get_entry(actor, kind, id).ok(),
            None => None,
        };
        Ok(FieldSearch {
            query,
            groups,
            best,
        })
    }
}

/// Andere Einträge im selben Thema, die neuesten zuerst (höchstens drei).
fn topic_mates(repo: &Repo<'_>, ws: Id, row: &EntryRow) -> Result<Vec<(String, Id)>> {
    let Some(topic) = row.topic_id else {
        return Ok(Vec::new());
    };
    let baseline = 0;
    let filter = EntryFilter {
        topic: Some(topic),
        notes: true,
        knowledge: true,
        ..EntryFilter::default()
    };
    let (rows, _) = repo.list_entries(ws, ws, baseline, now(), &filter, None, 4)?;
    Ok(rows
        .into_iter()
        .filter(|r| !(r.kind == row.kind && r.id == row.id))
        .take(3)
        .map(|r| (r.kind, r.id))
        .collect())
}

impl Service {
    /// Löscht einen schon gelöschten Eintrag endgültig (nur Nutzer, nie Agenten).
    pub fn purge_entry(
        &self,
        actor: &Actor,
        kind: EntryKind,
        id: Id,
        version: Option<i64>,
    ) -> Result<()> {
        if actor.source == blossom_domain::Source::Agent {
            return Err(Error::UserOnly);
        }
        let (scope, k) = match kind {
            EntryKind::Note => (Scope::NotesWrite, "note"),
            EntryKind::Knowledge => (Scope::KnowledgeWrite, "knowledge"),
        };
        crate::require(actor, scope)?;
        crate::require_right(actor, blossom_domain::Right::Delete)?;
        let ws = actor.workspace_id();
        self.notify(self.store.write(|repo| {
            let current = match kind {
                EntryKind::Note => repo.get_note(ws, id)?.map(|n| (n.version, n.deleted_at)),
                EntryKind::Knowledge => repo
                    .get_knowledge(ws, id)?
                    .map(|n| (n.version, n.deleted_at)),
            };
            let (current, deleted) = current.ok_or(Error::NotFound)?;
            if deleted.is_none() {
                return Err(Error::conflict("entry is not in the trash", Some(current)));
            }
            crate::error::check_version(version, current)?;
            if !repo.purge_entry(ws, k, id)? {
                return Err(Error::NotFound);
            }
            repo.insert_audit(ws, actor.client_id, "purge", &format!("{k}:{id}"), now())?;
            Ok(())
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_roundtrip() {
        let id = Id::new();
        assert_eq!(
            decode_cursor(&encode_cursor(1_797_999_940_000, id)),
            Some((1_797_999_940_000, id))
        );
        for bad in [
            "",
            "x",
            "1.zz",
            "1.00",
            "g.00112233445566778899aabbccddeeff",
        ] {
            assert_eq!(decode_cursor(bad), None, "{bad}");
        }
    }

    use blossom_domain::{NewNote, Source};

    use crate::Store;

    fn setup() -> (Service, Actor) {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let owner = svc.ensure_owner("a@example.com").unwrap();
        svc.use_start_fields(owner).unwrap();
        let a = Actor {
            owner_id: owner,
            client_id: None,
            source: Source::Web,
            scopes: vec![Scope::Admin],
            rights: Default::default(),
        };
        (svc, a)
    }

    fn note(svc: &Service, a: &Actor, path: &str, body: &str) -> Id {
        svc.create_note(
            a,
            NewNote {
                title: path.into(),
                path: Some(path.into()),
                body_md: body.into(),
                ..NewNote::default()
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn lists_pages_filters_and_detail() {
        let (svc, a) = setup();
        let ids: Vec<Id> = (0..5)
            .map(|i| {
                note(
                    &svc,
                    &a,
                    &format!("Projekte/Garten/Beete/N{i}.md"),
                    "Die Plane hält Regen ab.",
                )
            })
            .collect();
        let loose = note(&svc, &a, "Inbox/Zettel.md", "Plane nachmessen");
        svc.list_fields(&a).unwrap(); // leitet ab

        let all = svc
            .list_entries(
                &a,
                &EntryQuery {
                    limit: Some(4),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!((all.items.len(), all.total), (4, 6));
        let rest = svc
            .list_entries(
                &a,
                &EntryQuery {
                    limit: Some(4),
                    cursor: all.next_cursor.clone(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(rest.items.len(), 2);
        assert!(rest.next_cursor.is_none());
        let seen: std::collections::HashSet<Id> =
            all.items.iter().chain(&rest.items).map(|e| e.id).collect();
        assert_eq!(seen.len(), 6);

        let un = svc
            .list_entries(
                &a,
                &EntryQuery {
                    unassigned: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!((un.total, un.items[0].id), (1, loose));
        assert!(un.items[0].placement.is_none());
        let proj = svc
            .list_entries(
                &a,
                &EntryQuery {
                    field: Some("projekte".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(proj.total, 5);
        let topic = proj.items[0]
            .placement
            .as_ref()
            .unwrap()
            .topic
            .clone()
            .unwrap();
        assert_eq!(topic.name, "Beete");
        let by_topic = svc
            .list_entries(
                &a,
                &EntryQuery {
                    topic: Some(topic.id),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(by_topic.total, 5);
        assert!(matches!(
            svc.list_entries(
                &a,
                &EntryQuery {
                    unassigned: true,
                    field: Some("x".into()),
                    ..Default::default()
                }
            ),
            Err(Error::Validation(_))
        ));
        assert!(matches!(
            svc.list_entries(
                &a,
                &EntryQuery {
                    cursor: Some("kaputt".into()),
                    ..Default::default()
                }
            ),
            Err(Error::Validation(_))
        ));

        let d = svc.get_entry(&a, EntryKind::Note, ids[0]).unwrap();
        assert_eq!(d.text, "Die Plane hält Regen ab.");
        assert_eq!(d.path.as_deref(), Some("Projekte/Garten/Beete/N0.md"));
        assert_eq!(
            d.links
                .iter()
                .filter(|l| l.relation == "same_topic")
                .count(),
            3
        );
        assert!(matches!(
            svc.get_entry(&a, EntryKind::Knowledge, ids[0]),
            Err(Error::NotFound)
        ));

        // Papierkorb
        svc.delete_note(&a, loose, None).unwrap();
        let trash = svc
            .list_entries(
                &a,
                &EntryQuery {
                    deleted: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(trash.total, 1);
        assert_eq!(
            svc.list_entries(&a, &EntryQuery::default()).unwrap().total,
            5
        );
    }

    #[test]
    fn search_groups_by_field() {
        let (svc, a) = setup();
        note(
            &svc,
            &a,
            "Projekte/Garten/Plane.md",
            "Die alte Plane hält Regen ab.",
        );
        note(&svc, &a, "Arbeit/Plane.md", "Plane für das Zelt");
        note(&svc, &a, "Inbox/Loses.md", "Plane nachmessen");
        note(&svc, &a, "Projekte/Anderes.md", "Nichts dazu");
        svc.list_fields(&a).unwrap();
        let r = svc
            .search_fields(
                &a,
                &FieldSearchQuery {
                    q: "Plane".into(),
                    per_field: Some(5),
                    include_expired: false,
                },
            )
            .unwrap();
        let fields: Vec<_> = r.groups.iter().map(|g| g.field.as_deref()).collect();
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[2], None, "ohne Feld zuletzt");
        let share: f64 = r.groups.iter().map(|g| g.share).sum();
        assert!((share - 1.0).abs() < 1e-9, "{share}");
        assert_eq!(r.groups[2].share, 0.0);
        assert!(r.groups.iter().all(|g| g.total == 1 && g.hits.len() == 1));
        assert!(r.best.is_some());
        assert!(r.groups[0].hits[0].snippet.contains("**Plane**"));
        let none = svc
            .search_fields(
                &a,
                &FieldSearchQuery {
                    q: "Zzzz".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(none.groups.is_empty() && none.best.is_none());
    }

    #[test]
    fn other_workspace_sees_nothing() {
        let (svc, a) = setup();
        note(&svc, &a, "Projekte/X.md", "Geheim Zeppelin");
        let b = Actor {
            owner_id: svc.ensure_owner("b@example.com").unwrap(),
            ..a.clone()
        };
        assert_eq!(
            svc.list_entries(&b, &EntryQuery::default()).unwrap().total,
            0
        );
        assert!(
            svc.search_fields(
                &b,
                &FieldSearchQuery {
                    q: "Zeppelin".into(),
                    ..Default::default()
                }
            )
            .unwrap()
            .groups
            .is_empty()
        );
    }
}
