//! Verlauf der Einstellungen mit Rückgängig. Es gibt keine eigene Tabelle: Jede Änderung
//! der Datei schreibt ohnehin eine Revision (Art `settings`); der Verlauf vergleicht die
//! wirksamen Werte aufeinanderfolgender Revisionen je Schlüssel. Ein Zurücknehmen trägt
//! `undo_of` in seinem Snapshot.

use std::collections::BTreeMap;

use blossom_domain::{Actor, Timestamp, now};
use blossom_store::{EntityKind, Repo};
use serde::Serialize;
use serde_json::{Map, Value as Json};

use super::{MAX_SETTINGS_BYTES, SETTINGS_HEADER, Settings, analyze, apply, invalid, parse, view};
use crate::{Error, Result, Service, audit, server_config::is_user};

/// Aufbewahrt werden die letzten so vielen Änderungen.
pub const HISTORY_RETENTION: usize = 200;
/// Größere Werte werden nicht in den Verlauf übernommen.
pub const HISTORY_MAX_VALUE_BYTES: usize = 16 * 1024;
const DEFAULT_LIMIT: usize = 50;
/// So viele Revisionen werden höchstens ausgewertet (Aufbewahrung plus Reserve für
/// Änderungen ohne Wirkung).
const SCAN_LIMIT: usize = HISTORY_RETENTION + 100;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SettingsAuthor {
    /// `user` oder `agent`.
    pub kind: &'static str,
    /// Nur bei Agenten.
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SettingChange {
    pub key: String,
    /// Alter Wert, `null` = Standard.
    pub old: Json,
    /// Neuer Wert, `null` = Standard.
    pub new: Json,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SettingsChange {
    /// Version der Einstellungs-Datei nach der Änderung.
    pub version: i64,
    #[schema(value_type = i64)]
    pub at: Timestamp,
    pub author: SettingsAuthor,
    pub changes: Vec<SettingChange>,
    /// Gesetzt, wenn diese Änderung eine andere zurücknimmt.
    pub undo_of: Option<i64>,
    /// Gesetzt, wenn sie schon zurückgenommen wurde.
    pub undone_by: Option<i64>,
    /// Ein Wert war zu groß zum Speichern: nicht zurücknehmbar.
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SettingsHistory {
    pub items: Vec<SettingsChange>,
    pub total: usize,
    /// Wert für `cursor`, wenn es noch ältere Einträge gibt.
    pub next_cursor: Option<String>,
}

/// Wirksame Werte einer Revision (Schlüssel → Wert); eine kaputte Datei zählt als leer.
fn effective(snapshot: &str) -> (BTreeMap<String, Json>, Option<i64>) {
    let v: Json = serde_json::from_str(snapshot).unwrap_or(Json::Null);
    let undo_of = v.get("undo_of").and_then(Json::as_i64);
    let map = v
        .get("toml")
        .and_then(Json::as_str)
        .and_then(|t| parse(t).ok())
        .map(|doc| {
            let mut map: BTreeMap<String, Json> = analyze(&doc)
                .0
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect();
            if let Some(fields) = super::fields::explicit(&doc) {
                map.insert("ui.fields".to_owned(), fields);
            }
            map
        })
        .unwrap_or_default();
    (map, undo_of)
}

fn too_big(v: &Json) -> bool {
    serde_json::to_string(v).map_or(true, |s| s.len() > HISTORY_MAX_VALUE_BYTES)
}

struct Entry {
    change: SettingsChange,
    /// Vollständige alte Werte für das Zurücknehmen (nur, wenn nicht abgeschnitten).
    old: BTreeMap<String, Json>,
}

/// Alle Änderungen, neueste zuerst. Revisionen ohne wirksame Änderung (nur Kommentare)
/// fehlen. `undone_by` kommt aus den späteren Zurücknahmen.
fn build(repo: &Repo<'_>, actor: &Actor) -> Result<Vec<Entry>> {
    let mut rows = repo.list_revisions(actor.owner_id, EntityKind::Settings, actor.owner_id)?;
    // Neueste zuerst: nur die jüngsten Revisionen laden und parsen. Die älteste dient nur als
    // Vergleichsbasis und erscheint selbst nicht im Verlauf.
    let truncated_base = rows.len() > SCAN_LIMIT;
    rows.truncate(SCAN_LIMIT);
    rows.sort_by_key(|r| r.version);
    let base_version = truncated_base.then(|| rows[0].version);
    let mut names: BTreeMap<blossom_domain::Id, (bool, String)> = BTreeMap::new();
    for c in repo.list_clients(actor.owner_id)? {
        names.insert(c.id, (c.kind == "agent", c.name));
    }
    let mut prev: BTreeMap<String, Json> = BTreeMap::new();
    let mut out: Vec<Entry> = Vec::new();
    for r in rows {
        let (cur, undo_of) = effective(&r.snapshot);
        let mut changes = Vec::new();
        let mut old = BTreeMap::new();
        let mut truncated = false;
        for key in prev
            .keys()
            .chain(cur.keys())
            .collect::<std::collections::BTreeSet<_>>()
        {
            let (a, b) = (prev.get(key), cur.get(key));
            if a == b {
                continue;
            }
            if a.is_some_and(too_big) || b.is_some_and(too_big) {
                truncated = true;
                changes.push(SettingChange {
                    key: key.clone(),
                    old: Json::Null,
                    new: Json::Null,
                });
                continue;
            }
            old.insert(key.clone(), a.cloned().unwrap_or(Json::Null));
            changes.push(SettingChange {
                key: key.clone(),
                old: a.cloned().unwrap_or(Json::Null),
                new: b.cloned().unwrap_or(Json::Null),
            });
        }
        prev = cur;
        if changes.is_empty() || base_version == Some(r.version) {
            continue;
        }
        let author = match r.client_id.and_then(|id| names.get(&id)) {
            Some((true, name)) => SettingsAuthor {
                kind: "agent",
                name: Some(name.clone()),
            },
            _ => SettingsAuthor {
                kind: "user",
                name: None,
            },
        };
        out.push(Entry {
            change: SettingsChange {
                version: r.version,
                at: r.ts,
                author,
                changes,
                undo_of,
                undone_by: None,
                truncated,
            },
            old,
        });
    }
    // Aufsteigend durchgehen: Wird eine Rücknahme selbst zurückgenommen („Wiederholen“),
    // gilt das Original wieder als nicht zurückgenommen.
    let mut undos: Vec<(i64, i64)> = out
        .iter()
        .filter_map(|e| e.change.undo_of.map(|t| (t, e.change.version)))
        .collect();
    undos.sort_by_key(|(_, by)| *by);
    for (target, by) in undos {
        let mut original = None;
        if let Some(e) = out.iter_mut().find(|e| e.change.version == target) {
            e.change.undone_by = Some(by);
            original = e.change.undo_of;
        }
        if let Some(orig) = original
            && let Some(e) = out.iter_mut().find(|e| e.change.version == orig)
            && e.change.undone_by == Some(target)
        {
            e.change.undone_by = None;
        }
    }
    out.reverse();
    Ok(out)
}

fn require_user(actor: &Actor) -> Result<()> {
    if is_user(actor) {
        Ok(())
    } else {
        Err(Error::UserOnly)
    }
}

impl Service {
    /// Verlauf der Einstellungen, neueste zuerst. Nur Nutzer, nie Agenten.
    pub fn settings_history(
        &self,
        actor: &Actor,
        cursor: Option<i64>,
        limit: Option<usize>,
    ) -> Result<SettingsHistory> {
        require_user(actor)?;
        let mut all = self.store.read(|repo| build(repo, actor))?;
        all.truncate(HISTORY_RETENTION);
        let total = all.len();
        let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, HISTORY_RETENTION);
        let rest: Vec<_> = all
            .into_iter()
            .filter(|e| cursor.is_none_or(|c| e.change.version < c))
            .collect();
        let more = rest.len() > limit;
        let items: Vec<SettingsChange> = rest.into_iter().take(limit).map(|e| e.change).collect();
        let next_cursor = more
            .then(|| items.last().map(|c| c.version.to_string()))
            .flatten();
        Ok(SettingsHistory {
            items,
            total,
            next_cursor,
        })
    }

    /// Setzt die Schlüssel einer früheren Änderung auf ihren alten Wert. Das ist selbst eine
    /// neue Version (`undo_of`). Nur Nutzer. 409, wenn schon zurückgenommen, nicht
    /// zurücknehmbar oder ein Schlüssel seitdem erneut geändert wurde.
    pub fn undo_settings(&self, actor: &Actor, version: i64) -> Result<Settings> {
        require_user(actor)?;
        self.store.write(|repo| {
            let (current, current_version) = match repo.get_settings(actor.owner_id)? {
                Some((toml, v, _)) => (toml, v),
                None => (SETTINGS_HEADER.to_owned(), 0),
            };
            let entries = build(repo, actor)?;
            let Some(entry) = entries.into_iter().find(|e| e.change.version == version) else {
                return Err(Error::NotFound);
            };
            let c = &entry.change;
            if c.truncated {
                return Err(Error::conflict(
                    "change too large to undo",
                    Some(current_version),
                ));
            }
            if c.undone_by.is_some() {
                return Err(Error::conflict(
                    "change already undone",
                    Some(current_version),
                ));
            }
            let (now_values, _) = effective(&serde_json::json!({ "toml": current }).to_string());
            let conflicting: Vec<String> = c
                .changes
                .iter()
                .filter(|ch| now_values.get(&ch.key).unwrap_or(&Json::Null) != &ch.new)
                .map(|ch| ch.key.clone())
                .collect();
            if !conflicting.is_empty() {
                return Err(Error::UndoConflict {
                    message: format!("keys changed since version {version}"),
                    current_version,
                    conflicting_keys: conflicting,
                });
            }
            let mut set = Map::new();
            let mut reset = Vec::new();
            for (key, old) in &entry.old {
                if old.is_null() {
                    reset.push(key.clone());
                } else {
                    set.insert(key.clone(), old.clone());
                }
            }
            let next = apply(&current, &set, &reset)?;
            // Dieselben Prüfungen wie beim normalen Ändern: ein Feld mit Themen oder
            // Einträgen bleibt (409), neue Felder lösen die Ableitung aus.
            super::check_fields_change(repo, actor, &current, &next)?;
            if super::fields_in(Some(&current)) != super::fields_in(Some(&next)) {
                crate::derive::run(repo, actor, &super::fields_in(Some(&next)))?;
            }
            if next.len() > MAX_SETTINGS_BYTES {
                return Err(invalid(format!(
                    "settings file larger than {MAX_SETTINGS_BYTES} bytes"
                )));
            }
            let new_version = current_version + 1;
            let ts = now();
            repo.put_settings(actor.owner_id, &next, new_version, ts)?;
            audit::record(
                repo,
                actor,
                EntityKind::Settings,
                actor.owner_id,
                new_version,
                &serde_json::json!({ "toml": next, "undo_of": version }),
                "undo",
                ts,
            )?;
            let mut s = view(next, new_version, Some(ts));
            super::font_state(repo, actor.owner_id, &mut s)?;
            Ok(s)
        })
    }
}
