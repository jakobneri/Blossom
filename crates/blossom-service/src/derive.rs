//! Ableitung von Feld und Thema aus dem Bestand (ADR 0026, Punkt 5). Wiederholbar: sie
//! berührt nur nicht zugeordnete Einträge und solche mit Herkunft `derived`, ändert nie den
//! Ordnerpfad und legt nie ein Thema neben ein gleichnamiges an.

use std::collections::{HashMap, HashSet};

use blossom_domain::{
    Actor, Entity, Id, NodeKind, REL_MENTIONS, REL_PART_OF, normalize_entity_name, now,
};
use blossom_store::{EntityBrief, Repo};

use crate::{Result, settings::FieldConfig};

/// Obergrenze für das Hinaufwandern entlang `part_of`.
const MAX_CHAIN: usize = 8;

/// Was die Ableitung für einen Eintrag ergibt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decision {
    pub field: String,
    pub topic: Option<TopicTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TopicTarget {
    /// Vorhandene Entität; `map` heißt, sie ist noch keinem Feld zugeordnet.
    Existing { id: Id, map: bool },
    /// Gibt es noch nicht: wird als Thema angelegt.
    New(String),
}

/// Wissen über Felder, Entitäten und Themen für die Entscheidung. Rein, ohne Datenbank.
pub(crate) struct Context<'a> {
    fields: &'a [FieldConfig],
    names: HashMap<Id, &'a EntityBrief>,
    by_norm: HashMap<&'a str, Vec<Id>>,
    parent: HashMap<Id, Id>,
    topic_field: HashMap<Id, String>,
}

/// Ohne führende Nummer (`01-`, `2_`), klein.
fn clean(segment: &str) -> String {
    let s = segment.trim();
    let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
    let stripped = if rest.len() < s.len() && rest.starts_with(['-', '_']) {
        rest[1..].trim()
    } else {
        s
    };
    normalize_entity_name(stripped)
}

/// Anzeigename eines Segments: ohne führende Nummer, Schreibweise bleibt.
fn display(segment: &str) -> String {
    let s = segment.trim();
    let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest.len() < s.len() && rest.starts_with(['-', '_']) {
        rest[1..].trim().to_owned()
    } else {
        s.to_owned()
    }
}

/// Reine Zahlen, Datumsangaben und `Inbox` taugen nicht als Thema.
fn meaningful(segment: &str) -> bool {
    let c = clean(segment);
    let dateish = !c.is_empty()
        && c.chars()
            .all(|ch| ch.is_ascii_digit() || "-._ ".contains(ch));
    !(c.is_empty() || dateish || c == "inbox")
}

impl<'a> Context<'a> {
    pub(crate) fn new(
        fields: &'a [FieldConfig],
        entities: &'a [EntityBrief],
        parent: HashMap<Id, Id>,
        topic_field: HashMap<Id, String>,
    ) -> Self {
        let mut by_norm: HashMap<&str, Vec<Id>> = HashMap::new();
        for e in entities {
            by_norm.entry(e.norm_name.as_str()).or_default().push(e.id);
        }
        Self {
            fields,
            names: entities.iter().map(|e| (e.id, e)).collect(),
            by_norm,
            parent,
            topic_field,
        }
    }

    fn field_named(&self, norm: &str) -> Option<&'a str> {
        self.fields
            .iter()
            .find(|f| clean(&f.name) == norm || f.id == norm)
            .map(|f| f.id.as_str())
    }

    /// Feld und Thema einer Entität: erst ihre eigene Zuordnung, dann hinauf über `part_of`
    /// bis zu einem Thema mit Feld oder zu einem Wort, das ein Feld heißt.
    fn chain(&self, entity: Id) -> Option<Decision> {
        let mut cur = entity;
        for _ in 0..MAX_CHAIN {
            let norm = self.names.get(&cur).map(|e| e.norm_name.as_str());
            let field = self
                .topic_field
                .get(&cur)
                .map(String::as_str)
                .or_else(|| norm.and_then(|n| self.field_named(n)));
            if let Some(field) = field {
                let is_word = !self.topic_field.contains_key(&cur) && cur == entity;
                let topic = (!is_word).then(|| TopicTarget::Existing {
                    id: entity,
                    map: !self.topic_field.contains_key(&entity),
                });
                return Some(Decision {
                    field: field.to_owned(),
                    topic,
                });
            }
            cur = *self.parent.get(&cur)?;
        }
        None
    }

    /// Das Thema `name` im Feld: vorhandenes dort, sonst eine noch freie gleichnamige
    /// Entität, sonst neu. Ist der Name schon anderswo vergeben oder mehrdeutig, bleibt der
    /// Eintrag direkt im Feld, statt ein zweites gleichnamiges Thema anzulegen.
    fn topic_in(&self, field: &str, name: &str) -> Option<TopicTarget> {
        let norm = normalize_entity_name(name);
        let same = self
            .by_norm
            .get(norm.as_str())
            .map_or(&[][..], Vec::as_slice);
        if let Some(id) = same
            .iter()
            .find(|id| self.topic_field.get(id).is_some_and(|f| f == field))
        {
            return Some(TopicTarget::Existing {
                id: *id,
                map: false,
            });
        }
        match same {
            [] => Some(TopicTarget::New(name.to_owned())),
            [id] if !self.topic_field.contains_key(id) => {
                Some(TopicTarget::Existing { id: *id, map: true })
            }
            _ => None,
        }
    }

    /// Notiz: aus den Ordnern des Pfads ohne Dateinamen.
    pub(crate) fn decide_note(&self, path: &str) -> Option<Decision> {
        let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        parts.pop(); // Dateiname
        if let Some(at) = parts
            .iter()
            .position(|s| self.field_named(&clean(s)).is_some())
        {
            let field = self.field_named(&clean(parts[at]))?;
            let topic = parts[at + 1..]
                .iter()
                .rev()
                .find(|s| meaningful(s))
                .and_then(|s| self.topic_in(field, &display(s)));
            return Some(Decision {
                field: field.to_owned(),
                topic,
            });
        }
        // Kein Feld im Pfad: das letzte sinnvolle Segment als Thema, wenn es zu einem Feld führt.
        let seg = parts.iter().rev().find(|s| meaningful(s))?;
        match self.by_norm.get(clean(seg).as_str())?.as_slice() {
            [id] => self.chain(*id),
            _ => None,
        }
    }

    /// Wissen: die erwähnten Entitäten, die zu einem Feld führen, müssen sich einig sein.
    pub(crate) fn decide_knowledge(&self, mentioned: &[Id]) -> Option<Decision> {
        let found: Vec<Decision> = mentioned.iter().filter_map(|e| self.chain(*e)).collect();
        let field = &found.first()?.field;
        if found.iter().any(|d| &d.field != field) {
            return None;
        }
        let topics: HashSet<_> = found
            .iter()
            .filter_map(|d| d.topic.clone().map(|t| format!("{t:?}")))
            .collect();
        let topic = match (topics.len(), found.iter().find_map(|d| d.topic.clone())) {
            (1, Some(t)) => Some(t),
            _ => None,
        };
        Some(Decision {
            field: field.clone(),
            topic,
        })
    }
}

/// Zahlen eines Laufs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DeriveReport {
    pub placed: usize,
    pub topics_created: usize,
}

/// Läuft in der Transaktion des Aufrufers.
pub(crate) fn run(repo: &Repo<'_>, actor: &Actor, fields: &[FieldConfig]) -> Result<DeriveReport> {
    let ws = actor.workspace_id();
    let ts = now();
    let entities = repo.entity_briefs(ws)?;
    let edges = repo.all_edges(ws)?;
    let parent: HashMap<Id, Id> = edges
        .iter()
        .filter(|e| e.relation == REL_PART_OF)
        .map(|e| (e.src_id, e.dst_id))
        .collect();
    let topic_field: HashMap<Id, String> = repo
        .list_topics(ws)?
        .into_iter()
        .map(|t| (t.id, t.field_id))
        .collect();
    let mut mentions: HashMap<Id, Vec<Id>> = HashMap::new();
    for e in edges
        .iter()
        .filter(|e| e.relation == REL_MENTIONS && e.src_kind == NodeKind::Knowledge)
    {
        mentions.entry(e.src_id).or_default().push(e.dst_id);
    }
    let ctx = Context::new(fields, &entities, parent, topic_field);

    let mut decisions: Vec<(&str, Id, Decision)> = Vec::new();
    for (id, path) in repo.derivable_notes(ws)? {
        if let Some(d) = ctx.decide_note(&path) {
            decisions.push(("note", id, d));
        }
    }
    for id in repo.derivable_knowledge(ws)? {
        let list = mentions.get(&id).map_or(&[][..], Vec::as_slice);
        if let Some(d) = ctx.decide_knowledge(list) {
            decisions.push(("knowledge", id, d));
        }
    }

    let mut report = DeriveReport::default();
    let mut created: HashMap<(String, String), Id> = HashMap::new();
    let mut mapped: HashSet<Id> = HashSet::new();
    for (kind, entry, d) in decisions {
        let topic_id = match &d.topic {
            None => None,
            Some(TopicTarget::Existing { id, map }) => {
                if *map && mapped.insert(*id) {
                    repo.set_topic_field(ws, *id, &d.field)?;
                }
                Some(*id)
            }
            Some(TopicTarget::New(name)) => {
                let key = (d.field.clone(), normalize_entity_name(name));
                let id = match created.get(&key) {
                    Some(id) => *id,
                    None => {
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
                        repo.insert_entity(ws, &entity, &key.1)?;
                        repo.set_topic_field(ws, id, &d.field)?;
                        created.insert(key, id);
                        report.topics_created += 1;
                        id
                    }
                };
                Some(id)
            }
        };
        let target = match topic_id {
            Some(_) => (topic_id, None),
            None => (None, Some(d.field.as_str())),
        };
        repo.set_placement(ws, kind, entry, target, "derived", None, ts)?;
        report.placed += 1;
    }
    if report.placed > 0 {
        repo.insert_audit(
            ws,
            actor.client_id,
            "placement.derive",
            &format!("placed:{} topics:{}", report.placed, report.topics_created),
            ts,
        )?;
    }
    Ok(report)
}

/// Was ein Eintrag ohne Feld über sich verrät, rein: der erste sinnvolle Ordner einer Notiz
/// und für Wissen das oberste Thema, das es erwähnt.
#[derive(Debug, Default)]
pub(crate) struct Votes {
    /// Normalisierter Name zu (Anzeigename, Zahl Einträge).
    counts: HashMap<String, (String, usize)>,
}

impl Votes {
    fn add(&mut self, display_name: &str) {
        let norm = normalize_entity_name(display_name);
        let e = self
            .counts
            .entry(norm)
            .or_insert_with(|| (display_name.to_owned(), 0));
        e.1 += 1;
    }

    /// Absteigend nach Zahl, bei Gleichstand nach Namen: stabil von Lauf zu Lauf.
    pub(crate) fn ranked(self) -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = self.counts.into_values().collect();
        v.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
        });
        v
    }
}

/// Wörter, unter denen sich ein Feld sammeln könnte, aus den Einträgen ohne Feld (rein, ohne
/// Datenbank). `notes` sind Pfade, `knowledge` die Erwähnungen je Eintrag.
pub(crate) fn candidate_labels(
    fields: &[FieldConfig],
    entities: &[EntityBrief],
    parent: &HashMap<Id, Id>,
    topic_field: &HashMap<Id, String>,
    notes: &[String],
    knowledge: &[Vec<Id>],
) -> Votes {
    let by_id: HashMap<Id, &EntityBrief> = entities.iter().map(|e| (e.id, e)).collect();
    let named = |norm: &str| {
        fields
            .iter()
            .any(|f| clean(&f.name) == norm || f.id == norm)
    };
    let mut votes = Votes::default();
    for path in notes {
        let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        parts.pop();
        if let Some(seg) = parts.iter().find(|s| meaningful(s))
            && !named(&clean(seg))
        {
            votes.add(&display(seg));
        }
    }
    // Oberstes Thema einer Erwähnung; Personen und Themen mit Feld zählen nicht.
    let root_of = |start: Id| {
        let mut cur = start;
        for _ in 0..MAX_CHAIN {
            match parent.get(&cur) {
                Some(p) => cur = *p,
                None => break,
            }
        }
        cur
    };
    let usable = |id: Id| {
        by_id.get(&id).is_some_and(|e| {
            e.entity_type != "person"
                && meaningful(&e.name)
                && !named(&e.norm_name)
                && !topic_field.contains_key(&id)
        })
    };
    let mut freq: HashMap<Id, usize> = HashMap::new();
    let per_entry: Vec<Vec<Id>> = knowledge
        .iter()
        .map(|m| {
            let mut roots: Vec<Id> = m
                .iter()
                .map(|e| root_of(*e))
                .filter(|r| usable(*r))
                .collect();
            roots.sort();
            roots.dedup();
            roots
        })
        .collect();
    for roots in &per_entry {
        for r in roots {
            *freq.entry(*r).or_default() += 1;
        }
    }
    for roots in &per_entry {
        // Jeder Eintrag stimmt für das Thema, das am meisten Einträge verbindet.
        let best = roots.iter().max_by(|a, b| {
            freq[*a]
                .cmp(&freq[*b])
                .then_with(|| by_id[*b].name.cmp(&by_id[*a].name))
        });
        if let Some(b) = best {
            votes.add(&by_id[b].name);
        }
    }
    votes
}

/// Lädt, was `candidate_labels` braucht, aus der Datenbank.
pub(crate) fn load_candidates(
    repo: &Repo<'_>,
    actor: &Actor,
    fields: &[FieldConfig],
) -> Result<Votes> {
    let ws = actor.workspace_id();
    let entities = repo.entity_briefs(ws)?;
    let edges = repo.all_edges(ws)?;
    let parent: HashMap<Id, Id> = edges
        .iter()
        .filter(|e| e.relation == REL_PART_OF)
        .map(|e| (e.src_id, e.dst_id))
        .collect();
    let topic_field: HashMap<Id, String> = repo
        .list_topics(ws)?
        .into_iter()
        .map(|t| (t.id, t.field_id))
        .collect();
    let mut mentions: HashMap<Id, Vec<Id>> = HashMap::new();
    for e in edges
        .iter()
        .filter(|e| e.relation == REL_MENTIONS && e.src_kind == NodeKind::Knowledge)
    {
        mentions.entry(e.src_id).or_default().push(e.dst_id);
    }
    let notes: Vec<String> = repo
        .unplaced_notes(ws)?
        .into_iter()
        .map(|(_, path)| path)
        .collect();
    let knowledge: Vec<Vec<Id>> = repo
        .unplaced_knowledge(ws)?
        .into_iter()
        .map(|id| mentions.get(&id).cloned().unwrap_or_default())
        .collect();
    Ok(candidate_labels(
        fields,
        &entities,
        &parent,
        &topic_field,
        &notes,
        &knowledge,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(id: &str, name: &str) -> FieldConfig {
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

    fn ent(name: &str) -> EntityBrief {
        EntityBrief {
            id: Id::new(),
            name: name.into(),
            norm_name: normalize_entity_name(name),
            entity_type: "concept".into(),
        }
    }

    fn ctx<'a>(f: &'a [FieldConfig], e: &'a [EntityBrief]) -> Context<'a> {
        Context::new(f, e, HashMap::new(), HashMap::new())
    }

    /// Tabelle aus ADR 0026.
    #[test]
    fn labels_follow_part_of_roots_and_skip_people() {
        let (gaming, mc, sims, alex) = (ent("Gaming"), ent("Minecraft"), ent("Sims"), {
            let mut e = ent("Anna");
            e.entity_type = "person".into();
            e
        });
        let all = [gaming.clone(), mc.clone(), sims.clone(), alex.clone()];
        let parent = HashMap::from([(mc.id, gaming.id), (sims.id, gaming.id)]);
        let knowledge = vec![
            vec![mc.id, alex.id],
            vec![sims.id],
            vec![mc.id],
            vec![alex.id],
            vec![],
        ];
        let votes = candidate_labels(&[], &all, &parent, &HashMap::new(), &[], &knowledge);
        // Beide Spiele zählen für ihr Oberthema, die Person und der leere Eintrag nicht.
        assert_eq!(votes.ranked(), vec![("Gaming".to_owned(), 3)]);
    }

    #[test]
    fn notes_vote_by_first_meaningful_folder() {
        let notes = [
            "2025/Garten/a.md".to_owned(),
            "Garten/b.md".into(),
            "Inbox/c.md".into(),
        ];
        let f = [field("projekte", "Projekte")];
        let v = candidate_labels(&f, &[], &HashMap::new(), &HashMap::new(), &notes, &[]);
        assert_eq!(v.ranked(), vec![("Garten".to_owned(), 2)]);
    }

    #[test]
    fn adr_examples() {
        let fields = [field("projekte", "Projekte"), field("reisen", "Reisen")];
        let c = ctx(&fields, &[]);
        let d = c.decide_note("Projekte/Garten/01-Beete/Plan.md").unwrap();
        assert_eq!(
            (d.field.as_str(), d.topic),
            ("projekte", Some(TopicTarget::New("Beete".into())))
        );
        let d = c.decide_note("Projekte/Idee.md").unwrap();
        assert_eq!((d.field.as_str(), d.topic), ("projekte", None));
        let d = c.decide_note("Archiv/Reisen/2025/Packliste.md").unwrap();
        assert_eq!((d.field.as_str(), d.topic), ("reisen", None));
        assert_eq!(c.decide_note("Inbox/Zettel.md"), None);
        // Name oder ID, ohne Groß-/Kleinschreibung und ohne Nummer.
        assert_eq!(
            c.decide_note("02_REISEN/Italien/x.md").unwrap().field,
            "reisen"
        );
    }

    #[test]
    fn segments() {
        assert!(
            !meaningful("2025")
                && !meaningful("2025-03-14")
                && !meaningful("Inbox")
                && !meaningful("07")
        );
        assert!(meaningful("2025 Rückblick") && meaningful("01-Beete"));
        assert_eq!(display("01-Beete"), "Beete");
        assert_eq!(display("3D-Druck"), "3D-Druck");
    }

    #[test]
    fn existing_entities_are_reused_never_duplicated() {
        let fields = [field("projekte", "Projekte"), field("arbeit", "Arbeit")];
        let beete = ent("Beete");
        let kompost = ent("Kompost");
        let twin_a = ent("Server");
        let twin_b = ent("Server");
        let all = [beete.clone(), kompost.clone(), twin_a, twin_b];
        let topic_field = HashMap::from([(kompost.id, "arbeit".to_owned())]);
        let c = Context::new(&fields, &all, HashMap::new(), topic_field);
        // Freie gleichnamige Entität wird das Thema.
        let d = c.decide_note("Projekte/Beete/a.md").unwrap();
        assert_eq!(
            d.topic,
            Some(TopicTarget::Existing {
                id: beete.id,
                map: true
            })
        );
        // Schon in einem anderen Feld: direkt im Feld, kein zweites Thema.
        assert_eq!(c.decide_note("Projekte/Kompost/a.md").unwrap().topic, None);
        // Mehrdeutig: ebenso.
        assert_eq!(c.decide_note("Projekte/Server/a.md").unwrap().topic, None);
    }

    #[test]
    fn part_of_leads_to_a_field() {
        let fields = [field("projekte", "Projekte")];
        let (word, garten, beete) = (ent("Projekte"), ent("Garten"), ent("Beete"));
        let all = [word.clone(), garten.clone(), beete.clone()];
        let parent = HashMap::from([(garten.id, word.id), (beete.id, garten.id)]);
        let c = Context::new(&fields, &all, parent, HashMap::new());
        // Pfad ohne Feld, aber das Thema führt über part_of zu einem Feld.
        let d = c.decide_note("Sammlung/Garten/x.md").unwrap();
        assert_eq!(d.field, "projekte");
        assert_eq!(
            d.topic,
            Some(TopicTarget::Existing {
                id: garten.id,
                map: true
            })
        );
        // Das Feldwort selbst ist kein Thema.
        assert_eq!(c.decide_note("Projekte/x.md").unwrap().topic, None);
        let d = c.decide_note("Sammlung/Beete/x.md").unwrap();
        assert_eq!(d.field, "projekte");
        // Wissen: eindeutig, wenn alle Erwähnungen zum selben Feld führen.
        let d = c.decide_knowledge(&[beete.id]).unwrap();
        assert_eq!(
            d.topic,
            Some(TopicTarget::Existing {
                id: beete.id,
                map: true
            })
        );
        let d = c.decide_knowledge(&[beete.id, garten.id]).unwrap();
        assert_eq!((d.field.as_str(), d.topic), ("projekte", None));
        assert_eq!(c.decide_knowledge(&[ent("Fremd").id]), None);
        assert_eq!(c.decide_knowledge(&[]), None);
    }

    #[test]
    fn mentions_in_two_fields_stay_unassigned() {
        let fields = [field("a", "A"), field("b", "B")];
        let (wa, wb, x, y) = (ent("A"), ent("B"), ent("X"), ent("Y"));
        let all = [wa.clone(), wb.clone(), x.clone(), y.clone()];
        let parent = HashMap::from([(x.id, wa.id), (y.id, wb.id)]);
        let c = Context::new(&fields, &all, parent, HashMap::new());
        assert_eq!(c.decide_knowledge(&[x.id, y.id]), None);
    }
}
