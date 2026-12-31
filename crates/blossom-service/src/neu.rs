//! Felder, Themen und Gelesen-Marken der neuen Oberfläche (ADR 0026, docs/neu/vertrag.md).

use std::collections::HashMap;

use blossom_domain::{Actor, Id, Scope, Source, Timestamp, ValidationError, now};
use blossom_store::{PlacementCount, Repo};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result, Service,
    settings::{self, FieldColors, FieldTones},
};

/// Wie viele Einträge ein `POST /entries/read` höchstens nennt.
pub const MAX_READ_ITEMS: usize = 200;
const DAY_MS: i64 = 86_400_000;
/// Zeitraum, in dem geöffnete Einträge das Gewicht eines Felds bestimmen.
const USAGE_DAYS: i64 = 30;
/// So viele Titel stehen je Feld unter dem Namen.
const NEWEST_PER_FIELD: usize = 2;
/// Obergrenze der Zeilen, aus denen `newest` gewählt wird.
const NEWEST_SCAN: i64 = 200;

/// Art eines Eintrags in der Oberfläche; in der Datenbank bleiben beide getrennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Note,
    Knowledge,
}

impl EntryKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Knowledge => "knowledge",
        }
    }
}

/// Ein Thema mit Zahlen.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct TopicView {
    pub id: Id,
    pub name: String,
    /// ID des Felds.
    pub field: String,
    pub entries: i64,
    pub new_entries: i64,
    pub updated_at: Timestamp,
    pub version: i64,
}

/// Titel eines neuen Eintrags für die weiße Zeile unter dem Feldnamen.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct EntryTitle {
    pub kind: EntryKind,
    pub id: Id,
    pub title: String,
}

/// Ein Feld mit Gewicht, Farbtönen und Themen.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct FieldView {
    pub id: String,
    pub name: String,
    pub weight_day: f64,
    pub weight_evening: f64,
    /// 0,5 bis 1,5; der Client multipliziert es mit dem Gewicht der Tageszeit.
    pub usage: f64,
    pub entries: i64,
    pub new_entries: i64,
    /// Titel der neuesten neuen Einträge, neuester zuerst, höchstens zwei.
    pub newest: Vec<EntryTitle>,
    pub tones: FieldTones,
    pub topics: Vec<TopicView>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, utoipa::ToSchema)]
pub struct Counts {
    pub entries: i64,
    pub new_entries: i64,
}

/// Antwort von `GET /fields`.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct FieldsView {
    /// Reihenfolge um den Punkt.
    pub fields: Vec<FieldView>,
    /// Einträge ohne Feld, auch solche, deren Feld in den Einstellungen fehlt.
    pub unassigned: Counts,
    pub settings_version: i64,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadItem {
    pub kind: EntryKind,
    pub id: Id,
    /// Die Version, die der Client gesehen hat.
    pub version: i64,
}

/// Anfrage von `POST /entries/read`.
#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadRequest {
    pub items: Vec<ReadItem>,
}

/// Nutzer hinter dem Aufrufer. Gelesen-Marken gehören dem Nutzer, nicht dem Workspace.
pub(crate) fn reader(repo: &Repo<'_>, actor: &Actor) -> Result<Id> {
    Ok(match actor.client_id {
        Some(client) => repo.client_user(client, actor.owner_id)?,
        None => actor.owner_id,
    })
}

fn readable(actor: &Actor) -> Result<(bool, bool)> {
    let (notes, knowledge) = (actor.has(Scope::NotesRead), actor.has(Scope::KnowledgeRead));
    if notes || knowledge {
        Ok((notes, knowledge))
    } else {
        Err(Error::Forbidden(Scope::NotesRead))
    }
}

impl Service {
    /// IDs der Felder aus den Einstellungen des Aufrufers.
    pub(crate) fn known_fields(&self, actor: &Actor) -> Result<Vec<String>> {
        let toml = self
            .store
            .read(|r| r.get_settings(actor.owner_id))?
            .map(|s| s.0);
        Ok(settings::fields_in(toml.as_deref())
            .into_iter()
            .map(|f| f.id)
            .collect())
    }

    /// Einstellung `ui.filing.mode`: `auto`, `unsure` oder `ask`.
    pub(crate) fn filing_mode(&self, actor: &Actor) -> String {
        let toml = self
            .store
            .read(|r| r.get_settings(actor.owner_id))
            .ok()
            .flatten()
            .map(|(t, _, _)| t);
        settings::effective(toml.as_deref(), "ui.filing.mode")
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| "auto".into())
    }

    /// Felder aus den Einstellungen mit Themen, Zahlen, Gewicht und Farbtönen.
    pub fn list_fields(&self, actor: &Actor) -> Result<FieldsView> {
        self.list_fields_inner(actor, true)
    }

    fn list_fields_inner(&self, actor: &Actor, allow_grow: bool) -> Result<FieldsView> {
        crate::require_right(actor, blossom_domain::Right::Read)?;
        let (notes, knowledge) = readable(actor)?;
        let ws = actor.workspace_id();
        // Teams haben bis W4 keine eigene Datei: sie zeigen die Startfelder.
        let (toml, settings_version) = match self.store.read(|r| r.get_settings(actor.owner_id))? {
            Some((toml, version, _)) => (Some(toml), version),
            None => (None, 0),
        };
        let configured = settings::fields_in(toml.as_deref());
        let since = now() - USAGE_DAYS * DAY_MS;

        // Beim ersten Aufruf je Workspace einmal aus dem Bestand ableiten (ADR 0026, Punkt 5).
        // Nur mit Schreibrecht: ein Lesezugriff (z. B. Token nur mit notes:read oder Gast im Team)
        // darf keine Themen anlegen oder Zuordnungen schreiben; ein späterer Aufruf holt es nach.
        let key = format!("derived:{ws}");
        if actor.has(Scope::NotesWrite) && self.store.read(|r| r.meta_get(&key))?.is_none() {
            self.store.write(|repo| {
                if repo.meta_get(&key)?.is_none() {
                    crate::derive::run(repo, actor, &configured)?;
                    repo.meta_set(&key, now())?;
                }
                Ok::<_, Error>(())
            })?;
        }

        let (placed, topics, opened, (total, total_new), newest) = self.store.read(|repo| {
            let user = reader(repo, actor)?;
            let baseline = repo.read_baseline()?;
            Ok::<_, Error>((
                repo.placement_counts(ws, user, baseline, notes, knowledge)?,
                repo.list_topics(ws)?,
                repo.opened_by_field(ws, user, since)?,
                repo.entry_totals(ws, user, baseline, notes, knowledge)?,
                repo.newest_new(ws, user, baseline, notes, knowledge, NEWEST_SCAN)?,
            ))
        })?;

        let calm = settings::effective(toml.as_deref(), "ui.colors.calm")
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0);
        let mut views = assemble(&configured, &placed, &topics, calm);
        let (mut in_fields, mut new_in_fields) = (0, 0);
        for f in &views {
            in_fields += f.entries;
            new_in_fields += f.new_entries;
        }
        // Felder wachsen mit dem Inhalt (ADR 0027). Nur wenn der Nutzer selbst die Übersicht
        // lädt, nie auf Ruf eines Agenten, und nur, wenn sich seit dem letzten Mal etwas
        // geändert hat.
        if allow_grow && actor.source != Source::Agent && actor.has(Scope::NotesWrite) {
            let open = (total - in_fields).max(0);
            let key = format!("autogrow:{ws}");
            let fingerprint = total * 1_000_003 + open * 101 + configured.len() as i64;
            let relevant =
                open >= settings::grow::MIN_ENTRIES as i64 || configured.iter().any(|f| f.auto);
            if relevant && self.store.read(|r| r.meta_get(&key))? != Some(fingerprint) {
                let changed = self.store.write(|repo| settings::grow::run(repo, actor))?;
                self.store
                    .write(|r| Ok::<_, Error>(r.meta_set(&key, fingerprint)?))?;
                if changed {
                    return self.list_fields_inner(actor, false);
                }
            }
        }
        // Umbau (ADR 0033): höchstens einmal am Tag geprüft, ebenfalls nur auf Aufruf des Nutzers.
        if allow_grow
            && actor.source != Source::Agent
            && actor.has(Scope::NotesWrite)
            && total >= crate::reshape::MIN_TOTAL
            && self.reshape_if_due(actor)?
        {
            return self.list_fields_inner(actor, false);
        }
        // Ein eingeschränkter Agent kennt nur seine Felder und, wenn erlaubt, die nicht
        // zugeordneten Einträge; Gewichte und Zahlen rechnen nur darüber.
        let known: Vec<String> = views.iter().map(|f| f.id.clone()).collect();
        let visible = crate::visibility::visible_for(actor, &known);
        let mut opened = opened;
        if let Some(v) = &visible {
            views.retain(|f| v.fields.contains(&f.id));
            opened.retain(|(f, _)| v.fields.contains(f));
        }
        apply_usage(&mut views, &opened);
        for row in newest {
            let Some(f) = views.iter_mut().find(|f| f.id == row.field_id) else {
                continue;
            };
            if f.newest.len() < NEWEST_PER_FIELD {
                let kind = if row.kind == "note" {
                    EntryKind::Note
                } else {
                    EntryKind::Knowledge
                };
                f.newest.push(EntryTitle {
                    kind,
                    id: row.id,
                    title: headline(&row.title),
                });
            }
        }
        let mut unassigned = Counts {
            entries: (total - in_fields).max(0),
            new_entries: (total_new - new_in_fields).max(0),
        };
        if visible.is_some_and(|v| !v.unassigned) {
            unassigned = Counts::default();
        }
        Ok(FieldsView {
            fields: views,
            unassigned,
            settings_version,
        })
    }

    /// Merkt, welche Version eines Eintrags der Nutzer gesehen hat. Unbekannte und
    /// nicht lesbare Einträge werden übergangen.
    pub fn mark_entries_read(&self, actor: &Actor, req: ReadRequest) -> Result<()> {
        let (notes, knowledge) = readable(actor)?;
        if req.items.len() > MAX_READ_ITEMS {
            return Err(ValidationError::new(
                "items",
                format!("at most {MAX_READ_ITEMS} entries at once"),
            )
            .into());
        }
        let ts = now();
        self.store.write(|repo| {
            let user = reader(repo, actor)?;
            for item in &req.items {
                let allowed = match item.kind {
                    EntryKind::Note => notes,
                    EntryKind::Knowledge => knowledge,
                };
                if allowed && item.version >= 1 {
                    repo.mark_read(
                        actor.workspace_id(),
                        user,
                        item.kind.as_str(),
                        item.id,
                        item.version,
                        ts,
                    )?;
                }
            }
            Ok(())
        })
    }
}

/// Felder in der Reihenfolge der Einstellungen, jedes mit seinen Themen und Zahlen.
fn assemble(
    configured: &[settings::FieldConfig],
    placed: &[PlacementCount],
    topics: &[blossom_store::TopicRow],
    calm: f64,
) -> Vec<FieldView> {
    let by_topic: HashMap<Id, &PlacementCount> = placed
        .iter()
        .filter_map(|p| p.topic_id.map(|t| (t, p)))
        .collect();
    configured
        .iter()
        .map(|f| {
            let own = placed
                .iter()
                .filter(|p| p.field_id.as_deref() == Some(&f.id));
            let (entries, new_entries) =
                own.fold((0, 0), |(e, n), p| (e + p.entries, n + p.new_entries));
            let topics = topics
                .iter()
                .filter(|t| t.field_id == f.id)
                .map(|t| {
                    let counts = by_topic.get(&t.id);
                    TopicView {
                        id: t.id,
                        name: t.name.clone(),
                        field: t.field_id.clone(),
                        entries: counts.map_or(0, |c| c.entries),
                        new_entries: counts.map_or(0, |c| c.new_entries),
                        updated_at: counts.map_or(t.updated_at, |c| t.updated_at.max(c.newest)),
                        version: t.version,
                    }
                })
                .collect();
            FieldView {
                id: f.id.clone(),
                name: f.name.clone(),
                weight_day: f.weight_day,
                weight_evening: f.weight_evening,
                usage: 1.0,
                entries,
                new_entries,
                newest: Vec::new(),
                tones: settings::field_tones(
                    &FieldColors {
                        color: &f.color,
                        color_dark: &f.color_dark,
                        text: &f.text,
                        text_dark: &f.text_dark,
                    },
                    calm,
                ),
                topics,
            }
        })
        .collect()
}

/// Erste nicht leere Zeile, höchstens 80 Zeichen.
pub(crate) fn headline(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let line = line.trim_start_matches('#').trim();
    let mut out: String = line.chars().take(80).collect();
    if line.chars().count() > 80 {
        out.push('…');
    }
    out
}

/// `usage = 0,5 + min(1, Anteil × Anzahl der Felder / 2)`. Der Anteil zählt je Feld die in
/// den letzten 30 Tagen geöffneten Einträge plus die neuen. Ohne Daten ist `usage` 1.
fn apply_usage(fields: &mut [FieldView], opened: &[(String, i64)]) {
    let activity: Vec<f64> = fields
        .iter()
        .map(|f| {
            let open = opened
                .iter()
                .find(|(id, _)| *id == f.id)
                .map_or(0, |(_, n)| *n);
            (open + f.new_entries) as f64
        })
        .collect();
    let total: f64 = activity.iter().sum();
    if total <= 0.0 {
        return;
    }
    let count = fields.len() as f64;
    for (f, a) in fields.iter_mut().zip(activity) {
        f.usage = 0.5 + (a / total * count / 2.0).min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use blossom_domain::{Entity, NewKnowledge, NewNote, Source};
    use serde_json::json;

    use super::*;
    use crate::{ClientKind, SettingsPatch, Store};

    fn setup(email: &str) -> (Service, Actor) {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let user = svc.ensure_owner(email).unwrap();
        svc.use_start_fields(user).unwrap();
        let actor = Actor {
            owner_id: user,
            client_id: None,
            source: Source::Web,
            scopes: vec![Scope::Admin],
            rights: Default::default(),
        };
        (svc, actor)
    }

    fn agent(svc: &Service, user: Id) -> Actor {
        let (_, token) = svc
            .create_api_token(
                user,
                "Testagent",
                ClientKind::Agent,
                &[
                    Scope::NotesRead,
                    Scope::NotesWrite,
                    Scope::KnowledgeRead,
                    Scope::KnowledgeWrite,
                ],
            )
            .unwrap();
        svc.authenticate(&token).unwrap()
    }

    fn note(svc: &Service, a: &Actor, title: &str) -> blossom_domain::Note {
        svc.create_note(
            a,
            NewNote {
                title: title.into(),
                body_md: "Text".into(),
                ..NewNote::default()
            },
        )
        .unwrap()
    }

    fn topic(svc: &Service, ws: Id, name: &str, field: &str) -> Id {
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
            .write(|repo| {
                repo.insert_entity(ws, &e, &name.to_lowercase())?;
                repo.set_topic_field(ws, id, field)
            })
            .unwrap();
        id
    }

    fn place(svc: &Service, ws: Id, kind: &str, entry: Id, target: (Option<Id>, Option<&str>)) {
        svc.store
            .write(|repo| repo.set_placement(ws, kind, entry, target, "derived", None, 5))
            .unwrap();
    }

    #[test]
    fn new_instance_has_no_fields() {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let user = svc.ensure_owner("n@example.com").unwrap();
        let a = Actor {
            owner_id: user,
            client_id: None,
            source: Source::Web,
            scopes: vec![Scope::Admin],
            rights: Default::default(),
        };
        let v = svc.list_fields(&a).unwrap();
        assert!(v.fields.is_empty());
        assert_eq!((v.unassigned.entries, v.settings_version), (0, 0));
    }

    #[test]
    fn start_fields_without_data() {
        let (svc, a) = setup("a@example.com");
        let v = svc.list_fields(&a).unwrap();
        let ids: Vec<_> = v.fields.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["privat", "gaming", "netzwerk", "projekte", "arbeit"]);
        assert!(
            v.fields
                .iter()
                .all(|f| f.entries == 0 && f.usage == 1.0 && f.topics.is_empty())
        );
        assert_eq!(v.fields[0].tones.day, "#f7bccb");
        assert_eq!((v.unassigned.entries, v.settings_version), (0, 0));
    }

    #[test]
    fn counts_topics_and_unassigned() {
        let (svc, a) = setup("a@example.com");
        let ws = a.workspace_id();
        let (n1, n2, n3) = (
            note(&svc, &a, "Eins"),
            note(&svc, &a, "Zwei"),
            note(&svc, &a, "Drei"),
        );
        let k = svc
            .add_knowledge(
                &a,
                NewKnowledge {
                    content: "Fakt".into(),
                    ..NewKnowledge::default()
                },
            )
            .unwrap();
        let beete = topic(&svc, ws, "Beete", "projekte");
        place(&svc, ws, "note", n1.id, (Some(beete), None));
        place(&svc, ws, "note", n2.id, (None, Some("projekte")));
        place(
            &svc,
            ws,
            "knowledge",
            k.knowledge.id,
            (None, Some("gibt-es-nicht")),
        );
        let _ = n3;
        let v = svc.list_fields(&a).unwrap();
        let projekte = v.fields.iter().find(|f| f.id == "projekte").unwrap();
        assert_eq!(projekte.entries, 2);
        assert_eq!(projekte.topics.len(), 1);
        assert_eq!(
            (projekte.topics[0].entries, projekte.topics[0].name.as_str()),
            (1, "Beete")
        );
        // Ein Feld, das es nicht mehr gibt, zählt als nicht zugeordnet.
        assert_eq!(v.unassigned.entries, 2);
    }

    #[test]
    fn deleted_entries_do_not_count() {
        let (svc, a) = setup("a@example.com");
        let n = note(&svc, &a, "Weg");
        place(&svc, a.workspace_id(), "note", n.id, (None, Some("arbeit")));
        svc.delete_note(&a, n.id, None).unwrap();
        let v = svc.list_fields(&a).unwrap();
        assert_eq!(v.fields[4].entries + v.unassigned.entries, 0);
    }

    #[test]
    fn agent_entries_are_new_until_read() {
        let (svc, user) = setup("a@example.com");
        let bot = agent(&svc, user.owner_id);
        let mine = note(&svc, &user, "Von mir");
        let theirs = note(&svc, &bot, "Vom Agenten");
        let fact = svc
            .add_knowledge(
                &bot,
                NewKnowledge {
                    content: "Agentenwissen".into(),
                    ..NewKnowledge::default()
                },
            )
            .unwrap();
        // Nach der Einführung angelegt: Agent-Einträge sind neu, eigene nie.
        let new = |svc: &Service| svc.list_fields(&user).unwrap().unassigned.new_entries;
        assert_eq!(new(&svc), 2);

        let read =
            |items: Vec<ReadItem>| svc.mark_entries_read(&user, ReadRequest { items }).unwrap();
        let item = |kind, id, version| ReadItem { kind, id, version };
        read(vec![item(EntryKind::Note, theirs.id, 1)]);
        assert_eq!(new(&svc), 1);
        // Eine ältere Version ändert nichts, eine unbekannte wird übergangen.
        read(vec![
            item(EntryKind::Note, theirs.id, 0),
            item(EntryKind::Note, Id::new(), 1),
        ]);
        assert_eq!(new(&svc), 1);

        // Ändert der Agent den Eintrag, ist er wieder neu; ändert der Nutzer ihn, nicht.
        svc.update_note(
            &bot,
            theirs.id,
            blossom_domain::NotePatch {
                body_md: Some("neu".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(new(&svc), 2);
        place(
            &svc,
            user.workspace_id(),
            "note",
            theirs.id,
            (None, Some("arbeit")),
        );
        place(
            &svc,
            user.workspace_id(),
            "knowledge",
            fact.knowledge.id,
            (None, Some("arbeit")),
        );
        let arbeit = svc.list_fields(&user).unwrap().fields.remove(4);
        let titles: Vec<_> = arbeit
            .newest
            .iter()
            .map(|t| (t.kind, t.title.as_str()))
            .collect();
        assert_eq!(
            titles,
            [
                (EntryKind::Note, "Vom Agenten"),
                (EntryKind::Knowledge, "Agentenwissen")
            ]
        );
        read(vec![
            item(EntryKind::Note, theirs.id, 2),
            item(EntryKind::Knowledge, fact.knowledge.id, 1),
        ]);
        assert_eq!(new(&svc), 0);
        svc.update_note(
            &user,
            mine.id,
            blossom_domain::NotePatch {
                body_md: Some("x".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(new(&svc), 0);
    }

    #[test]
    fn read_marks_belong_to_the_user_and_workspace() {
        let (svc, a) = setup("a@example.com");
        let b = Actor {
            owner_id: svc.ensure_owner("b@example.com").unwrap(),
            ..a.clone()
        };
        let bot = agent(&svc, a.owner_id);
        let n = note(&svc, &bot, "Privat bei A");
        // B kennt den Eintrag nicht: Marke und Zahlen bleiben leer.
        svc.mark_entries_read(
            &b,
            ReadRequest {
                items: vec![ReadItem {
                    kind: EntryKind::Note,
                    id: n.id,
                    version: 1,
                }],
            },
        )
        .unwrap();
        assert_eq!(svc.list_fields(&a).unwrap().unassigned.new_entries, 1);
        assert_eq!(svc.list_fields(&b).unwrap().unassigned.entries, 0);
    }

    #[test]
    fn rights_limit_what_is_counted() {
        let (svc, a) = setup("a@example.com");
        note(&svc, &a, "Notiz");
        svc.add_knowledge(
            &a,
            NewKnowledge {
                content: "Fakt".into(),
                ..NewKnowledge::default()
            },
        )
        .unwrap();
        let only_notes = Actor {
            scopes: vec![Scope::NotesRead],
            ..a.clone()
        };
        assert_eq!(svc.list_fields(&only_notes).unwrap().unassigned.entries, 1);
        let nothing = Actor {
            scopes: vec![Scope::StatsRead],
            ..a.clone()
        };
        assert!(matches!(
            svc.list_fields(&nothing),
            Err(Error::Forbidden(_))
        ));
        let too_many = ReadRequest {
            items: (0..201)
                .map(|_| ReadItem {
                    kind: EntryKind::Note,
                    id: Id::new(),
                    version: 1,
                })
                .collect(),
        };
        assert!(matches!(
            svc.mark_entries_read(&a, too_many),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn usage_follows_opened_and_new_entries() {
        let (svc, a) = setup("a@example.com");
        let ws = a.workspace_id();
        let n = note(&svc, &a, "Oft gelesen");
        place(&svc, ws, "note", n.id, (None, Some("arbeit")));
        svc.mark_entries_read(
            &a,
            ReadRequest {
                items: vec![ReadItem {
                    kind: EntryKind::Note,
                    id: n.id,
                    version: 1,
                }],
            },
        )
        .unwrap();
        let v = svc.list_fields(&a).unwrap();
        let usage = |id: &str| v.fields.iter().find(|f| f.id == id).unwrap().usage;
        // Alles auf einem von fünf Feldern: Anteil 1 × 5 / 2 > 1, also gedeckelt auf 1,5.
        assert_eq!(usage("arbeit"), 1.5);
        assert_eq!(usage("privat"), 0.5);
    }

    #[test]
    fn field_changes_are_guarded() {
        let (svc, a) = setup("a@example.com");
        let ws = a.workspace_id();
        let bot = agent(&svc, a.owner_id);
        let patch = |set: serde_json::Value| SettingsPatch {
            set: set.as_object().unwrap().clone(),
            ..SettingsPatch::default()
        };
        // Neue Liste mit einem Feld mehr: der Nutzer darf, ein Agent nicht.
        let list =
            json!([{"id": "arbeit", "name": "Arbeit"}, {"name": "Reisen", "color": "#62b4ff"}]);
        assert!(matches!(
            svc.update_settings(&bot, patch(json!({"ui.fields": list}))),
            Err(Error::UserOnly)
        ));
        let saved = svc
            .update_settings(&a, patch(json!({"ui.fields": list})))
            .unwrap();
        let ids: Vec<_> = saved.values["ui"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids, ["arbeit", "reisen"]);
        assert!(saved.changed.contains(&"ui.fields".to_owned()));
        assert!(saved.toml.contains("[[ui.fields]]"));
        assert_eq!(svc.list_fields(&a).unwrap().fields.len(), 2);

        // Ein Feld mit Eintrag lässt sich nicht entfernen, auf keinem Weg.
        let n = note(&svc, &a, "Reise");
        place(&svc, ws, "note", n.id, (None, Some("reisen")));
        let only_work = json!([{"id": "arbeit", "name": "Arbeit"}]);
        for patch in [
            patch(json!({"ui.fields": only_work})),
            SettingsPatch {
                toml: Some("[[ui.fields]]\nid = \"arbeit\"\nname = \"Arbeit\"\n".into()),
                ..SettingsPatch::default()
            },
            SettingsPatch {
                reset: vec!["*".into()],
                ..SettingsPatch::default()
            },
            SettingsPatch {
                reset: vec!["ui.fields".into()],
                ..SettingsPatch::default()
            },
        ] {
            match svc.update_settings(&a, patch) {
                Err(Error::FieldNotEmpty { field, entries, .. }) => {
                    assert_eq!((field.as_str(), entries), ("reisen", 1))
                }
                other => panic!("expected field_not_empty, got {other:?}"),
            }
        }
        // Eine geänderte Id ist ein entferntes und ein neues Feld.
        let renamed =
            json!([{"id": "arbeit", "name": "Arbeit"}, {"id": "reisen-neu", "name": "Reisen"}]);
        assert!(matches!(
            svc.update_settings(&a, patch(json!({"ui.fields": renamed}))),
            Err(Error::FieldNotEmpty { .. })
        ));
        // Umbenennen geht, die Id bleibt.
        let ok = svc
            .update_settings(&a, patch(json!({"ui.fields.reisen.name": "Urlaub"})))
            .unwrap();
        assert_eq!(ok.values["ui"]["fields"][1]["name"], "Urlaub");
        assert_eq!(svc.list_fields(&a).unwrap().fields[1].entries, 1);
        // Ungültiges wird mit allen Problemen auf einmal abgelehnt.
        let bad = json!([{"name": ""}, {"name": "X", "color": "rot", "weight_day": 9}]);
        let Err(Error::Validation(e)) = svc.update_settings(&a, patch(json!({"ui.fields": bad})))
        else {
            panic!()
        };
        assert!(
            e.to_string().contains("ui.fields[0].name") && e.to_string().contains("weight_day")
        );
    }

    #[test]
    fn first_fetch_derives_from_paths_and_never_touches_them() {
        let (svc, a) = setup("a@example.com");
        let mk = |path: &str| {
            svc.create_note(
                &a,
                NewNote {
                    title: path.into(),
                    path: Some(path.into()),
                    body_md: "x".into(),
                    ..NewNote::default()
                },
            )
            .unwrap()
        };
        let beete = mk("Projekte/Garten/01-Beete/Plan.md");
        let idee = mk("Projekte/Idee.md");
        let zettel = mk("Inbox/Zettel.md");
        let user_set = mk("Arbeit/Meeting.md");
        place(
            &svc,
            a.workspace_id(),
            "note",
            user_set.id,
            (None, Some("privat")),
        );
        svc.store
            .write(|r| {
                r.set_placement(
                    a.workspace_id(),
                    "note",
                    user_set.id,
                    (None, Some("privat")),
                    "user",
                    None,
                    9,
                )
            })
            .unwrap();

        let v = svc.list_fields(&a).unwrap();
        let projekte = v.fields.iter().find(|f| f.id == "projekte").unwrap();
        assert_eq!((projekte.entries, projekte.topics.len()), (2, 1));
        assert_eq!(
            (projekte.topics[0].name.as_str(), projekte.topics[0].entries),
            ("Beete", 1)
        );
        assert_eq!(v.unassigned.entries, 1);
        // Vom Nutzer gesetztes bleibt, auch wenn der Pfad etwas anderes sagt.
        assert_eq!(
            v.fields.iter().find(|f| f.id == "privat").unwrap().entries,
            1
        );
        assert_eq!(
            v.fields.iter().find(|f| f.id == "arbeit").unwrap().entries,
            0
        );
        // Pfade bleiben unverändert.
        assert_eq!(
            svc.get_note(&a, beete.id).unwrap().path.as_str(),
            "Projekte/Garten/01-Beete/Plan.md"
        );
        assert_eq!(svc.get_note(&a, idee.id).unwrap().version, 1);

        // Zweiter Aufruf legt nichts doppelt an.
        let again = svc.list_fields(&a).unwrap();
        assert_eq!(
            again.fields.iter().map(|f| f.topics.len()).sum::<usize>(),
            1
        );

        // Ein neues Feld "Inbox" holt den offenen Zettel nach, ohne Rückfrage.
        let list = json!([{"id":"projekte","name":"Projekte"},{"id":"privat","name":"Privat"},{"id":"arbeit","name":"Arbeit"},{"id":"inbox","name":"Inbox"}]);
        svc.update_settings(
            &a,
            SettingsPatch {
                set: json!({"ui.fields": list}).as_object().unwrap().clone(),
                ..SettingsPatch::default()
            },
        )
        .unwrap();
        let v = svc.list_fields(&a).unwrap();
        assert_eq!(
            v.fields.iter().find(|f| f.id == "inbox").unwrap().entries,
            1
        );
        assert_eq!(v.unassigned.entries, 0);
        let _ = zettel;
    }

    // ---- Felder aus dem Inhalt (ADR 0027) ----

    fn fresh(email: &str) -> (Service, Actor) {
        let svc = Service::new(Store::open_in_memory().unwrap());
        let user = svc.ensure_owner(email).unwrap();
        let a = Actor {
            owner_id: user,
            client_id: None,
            source: Source::Web,
            scopes: vec![Scope::Admin],
            rights: Default::default(),
        };
        (svc, a)
    }

    fn in_folder(svc: &Service, a: &Actor, folder: &str, n: usize) -> Vec<Id> {
        let start = svc
            .store
            .read(|r| r.unplaced_notes(a.workspace_id()))
            .unwrap()
            .iter()
            .filter(|(_, p)| p.starts_with(&format!("{folder}/")))
            .count();
        (start..start + n)
            .map(|i| {
                svc.create_note(
                    a,
                    NewNote {
                        title: format!("{folder} {i}"),
                        path: Some(format!("{folder}/Notiz {i}.md")),
                        body_md: "x".into(),
                        ..NewNote::default()
                    },
                )
                .unwrap()
                .id
            })
            .collect()
    }

    fn names(v: &FieldsView) -> Vec<&str> {
        v.fields.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn fields_grow_from_content_and_stay_put() {
        let (svc, a) = fresh("g@example.com");
        in_folder(&svc, &a, "Garten", 3);
        in_folder(&svc, &a, "Reisen", 4);
        in_folder(&svc, &a, "Kochen", 2);
        let v = svc.list_fields(&a).unwrap();
        // Absteigend nach Zahl; „Kochen“ hat zu wenig Einträge.
        assert_eq!(names(&v), ["Reisen", "Garten"]);
        assert_eq!(
            v.fields.iter().map(|f| f.entries).collect::<Vec<_>>(),
            [4, 3]
        );
        assert_eq!(v.unassigned.entries, 2);
        // Ein zweiter Aufruf ändert nichts, auch die Reihenfolge nicht.
        let again = svc.list_fields(&a).unwrap();
        assert_eq!(names(&again), ["Reisen", "Garten"]);
        assert_eq!(again.settings_version, v.settings_version);
        // Kommt mehr dazu, entsteht ein neues Feld am Ende; die alten bleiben, wie sie sind.
        in_folder(&svc, &a, "Kochen", 1);
        let more = svc.list_fields(&a).unwrap();
        assert_eq!(names(&more), ["Reisen", "Garten", "Kochen"]);
        assert_eq!(more.fields[0].tones.day, v.fields[0].tones.day);
    }

    #[test]
    fn auto_fields_vanish_when_empty_but_user_fields_stay() {
        let (svc, a) = fresh("s@example.com");
        let garten = in_folder(&svc, &a, "Garten", 3);
        let reisen = in_folder(&svc, &a, "Reisen", 3);
        assert_eq!(names(&svc.list_fields(&a).unwrap()), ["Garten", "Reisen"]);
        // Der Nutzer ändert „Reisen“: ab da gehört es ihm.
        svc.update_settings(
            &a,
            SettingsPatch {
                set: serde_json::from_value(json!({"ui.fields.reisen.weight_day": 2.0})).unwrap(),
                ..Default::default()
            },
        )
        .unwrap();
        for id in garten.iter().chain(&reisen) {
            svc.delete_note(&a, *id, None).unwrap();
        }
        let v = svc.list_fields(&a).unwrap();
        assert_eq!(names(&v), ["Reisen"]);
    }

    #[test]
    fn agents_and_the_switch_do_not_create_fields() {
        let (svc, a) = fresh("x@example.com");
        in_folder(&svc, &a, "Garten", 3);
        let bot = agent(&svc, a.owner_id);
        assert!(svc.list_fields(&bot).unwrap().fields.is_empty());
        svc.update_settings(
            &a,
            SettingsPatch {
                set: serde_json::from_value(json!({"ui.fields_auto": false})).unwrap(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(svc.list_fields(&a).unwrap().fields.is_empty());
    }

    #[test]
    fn agents_cannot_flip_the_field_switches() {
        let (svc, a) = fresh("sw@example.com");
        let bot = agent(&svc, a.owner_id);
        for key in ["ui.fields_auto", "ui.fields_reshape"] {
            let set = SettingsPatch {
                set: serde_json::from_value(json!({ key: false })).unwrap(),
                ..Default::default()
            };
            assert!(matches!(
                svc.update_settings(&bot, set),
                Err(Error::UserOnly)
            ));
            let text = format!("[ui]\n{} = false\n", &key[3..]);
            let replace = SettingsPatch {
                toml: Some(text),
                ..Default::default()
            };
            assert!(matches!(
                svc.update_settings(&bot, replace),
                Err(Error::UserOnly)
            ));
            // Der Nutzer darf, ein Agent darf danach nicht zurückstellen.
            svc.update_settings(
                &a,
                SettingsPatch {
                    set: serde_json::from_value(json!({ key: false })).unwrap(),
                    ..Default::default()
                },
            )
            .unwrap();
            let reset = SettingsPatch {
                reset: vec![key.to_owned()],
                ..Default::default()
            };
            assert!(matches!(
                svc.update_settings(&bot, reset),
                Err(Error::UserOnly)
            ));
        }
        // Lesen bleibt erlaubt.
        svc.get_settings(&bot).unwrap();
    }

    #[test]
    fn existing_instances_keep_their_five_fields() {
        let (svc, a) = fresh("old@example.com");
        let ids = in_folder(&svc, &a, "Garten", 3);
        place(
            &svc,
            a.workspace_id(),
            "note",
            ids[0],
            (None, Some("privat")),
        );
        let (empty, e) = fresh("leer@example.com");
        assert_eq!(svc.pin_legacy_fields().unwrap(), 1);
        let toml = svc
            .store
            .read(|r| r.get_settings(a.owner_id))
            .unwrap()
            .unwrap()
            .0;
        // Wer vorher keine Automatik hatte, bekommt weder Wachsen noch Umbau.
        assert!(toml.contains("fields_auto = false") && toml.contains("fields_reshape = false"));
        let v = svc.list_fields(&a).unwrap();
        assert_eq!(
            names(&v),
            ["Privat", "Gaming", "Netzwerk", "Projekte", "Arbeit"]
        );
        assert_eq!(v.fields[0].entries, 1);
        // Pinnen schaltet das Wachsen aus: „Garten“ wird kein sechstes Feld.
        assert_eq!(svc.list_fields(&a).unwrap().fields.len(), 5);
        // Eine leere Instanz bekommt keine Felder.
        assert_eq!(empty.pin_legacy_fields().unwrap(), 0);
        assert!(empty.list_fields(&e).unwrap().fields.is_empty());
    }
}
