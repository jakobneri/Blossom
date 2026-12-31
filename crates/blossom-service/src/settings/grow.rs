//! Felder wachsen mit dem Inhalt (ADR 0027): Eine neue Instanz startet ohne Felder. Sammeln
//! sich Einträge ohne Feld unter einem Wort, legt Blossom dafür ein Feld an; ein so
//! angelegtes Feld, das leer wird, verschwindet wieder. Felder, die der Nutzer angelegt oder
//! angefasst hat, bleiben unberührt. Rein regelbasiert, ohne Modell und ohne Agent.

use blossom_domain::{Actor, now};
use blossom_store::{EntityKind, Repo};

use super::{FieldConfig, SETTINGS_HEADER, effective, fields, fields_in, parse};
use crate::{Result, Service, audit, derive};

/// Ab so vielen Einträgen unter einem Wort entsteht ein Feld.
pub(crate) const MIN_ENTRIES: usize = 3;
/// Bis zu dieser Zahl legt Blossom von sich aus Felder an (empfohlen sind bis zu 8).
pub(crate) const AUTO_TARGET: usize = 8;
const PIN_KEY: &str = "fields-pinned-v1";
const PIN_RESHAPE_KEY: &str = "fields-pinned-reshape-v1";

/// Sagt, welche Felder neu entstehen und welche vom Typ `auto` verschwinden. Rein.
pub(crate) fn plan(
    fields: &[FieldConfig],
    candidates: &[(String, usize)],
    empty_auto: &[String],
) -> (Vec<String>, Vec<String>) {
    let kept = fields.len() - empty_auto.len();
    let room = AUTO_TARGET.saturating_sub(kept);
    let add: Vec<String> = candidates
        .iter()
        .filter(|(name, n)| *n >= MIN_ENTRIES && super::fields::valid_name(name))
        .filter(|(name, _)| {
            !fields
                .iter()
                .any(|f| f.name.to_lowercase() == name.to_lowercase())
        })
        .take(room)
        .map(|(name, _)| name.clone())
        .collect();
    (add, empty_auto.to_vec())
}

/// Schreibt die Feld-Liste in die Einstellungen (Version plus eins, Revision und Audit).
pub(crate) fn save_fields(
    repo: &Repo<'_>,
    actor: &Actor,
    toml: &str,
    version: i64,
    next: &[FieldConfig],
) -> Result<()> {
    let mut doc = parse(toml)?;
    fields::write(&mut doc, next).map_err(|e| {
        crate::Error::Validation(blossom_domain::ValidationError::new("settings", e))
    })?;
    let text = doc.to_string();
    let (version, ts) = (version + 1, now());
    repo.put_settings(actor.owner_id, &text, version, ts)?;
    audit::record(
        repo,
        actor,
        EntityKind::Settings,
        actor.owner_id,
        version,
        &serde_json::json!({ "toml": text }),
        "update",
        ts,
    )?;
    Ok(())
}

/// Läuft in der Transaktion des Aufrufers. `true`, wenn sich die Felder geändert haben.
pub(crate) fn run(repo: &Repo<'_>, actor: &Actor) -> Result<bool> {
    let owner = actor.owner_id;
    let (toml, version) = match repo.get_settings(owner)? {
        Some((t, v, _)) => (t, v),
        None => (SETTINGS_HEADER.to_owned(), 0),
    };
    let on = effective(Some(&toml), "ui.fields_auto")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if !on {
        return Ok(false);
    }
    let current = fields_in(Some(&toml));
    let mut empty_auto = Vec::new();
    for f in current.iter().filter(|f| f.auto && !f.lock) {
        let (topics, entries) = repo.field_usage(actor.workspace_id(), &f.id)?;
        if topics == 0 && entries == 0 {
            empty_auto.push(f.id.clone());
        }
    }
    let candidates = if current.len() - empty_auto.len() < AUTO_TARGET {
        derive::load_candidates(repo, actor, &current)?.ranked()
    } else {
        Vec::new()
    };
    let (add, remove) = plan(&current, &candidates, &empty_auto);
    if add.is_empty() && remove.is_empty() {
        return Ok(false);
    }
    let mut next: Vec<FieldConfig> = current
        .into_iter()
        .filter(|f| !remove.contains(&f.id))
        .collect();
    for name in &add {
        let f = fields::new_auto_field(&next, name);
        next.push(f);
    }
    save_fields(repo, actor, &toml, version, &next)?;
    derive::run(repo, actor, &next)?;
    Ok(true)
}

/// Schreibt die fünf früheren Startfelder fest in die Datei und schaltet `ui.fields_auto`
/// aus, wenn die Datei noch keine Feld-Liste hat. `false`, wenn schon eine da ist.
fn pin_start_fields(repo: &Repo<'_>, owner: blossom_domain::Id, bump: bool) -> Result<bool> {
    let (toml, version) = match repo.get_settings(owner)? {
        Some((t, v, _)) => (t, v),
        None => (SETTINGS_HEADER.to_owned(), 0),
    };
    let mut doc = parse(&toml)?;
    if fields::explicit(&doc).is_some() {
        return Ok(false);
    }
    fields::write(&mut doc, &super::start_fields()).map_err(|e| {
        crate::Error::Validation(blossom_domain::ValidationError::new("settings", e))
    })?;
    if let Some(ui) = doc.get_mut("ui").and_then(|i| i.as_table_like_mut()) {
        ui.insert("fields_auto", toml_edit::value(false));
    }
    repo.put_settings(owner, &doc.to_string(), version + i64::from(bump), now())?;
    Ok(true)
}

impl Service {
    /// Gibt einem Workspace die fünf früheren Startfelder, falls er noch keine Feld-Liste hat
    /// (für Tests, die diese Felder voraussetzen; die Version der Einstellungen bleibt).
    pub fn use_start_fields(&self, owner: blossom_domain::Id) -> Result<()> {
        self.store
            .write(|repo| pin_start_fields(repo, owner, false).map(|_| ()))
    }

    /// Einmal beim Start: Instanzen, in denen schon etwas einem Feld zugeordnet ist und die
    /// keine Feld-Liste in der Datei haben, verließen sich auf die fünf alten Startfelder.
    /// Sie bekommen genau diese Felder fest in die Datei, mit ausgeschaltetem
    /// `ui.fields_auto`, damit sich für sie nichts ändert. Leere Instanzen starten ohne Felder.
    pub fn pin_legacy_fields(&self) -> Result<usize> {
        self.store.write(|repo| {
            let mut pinned = 0;
            if repo.meta_get(PIN_KEY)?.is_none() {
                for owner in repo.workspaces_with_placements()? {
                    if pin_start_fields(repo, owner, true)? {
                        pinned += 1;
                    }
                }
                repo.meta_set(PIN_KEY, now())?;
            }
            // ADR 0033: wer das Wachsen ausgeschaltet hat, bekommt auch den Umbau aus.
            if repo.meta_get(PIN_RESHAPE_KEY)?.is_none() {
                for owner in repo.workspaces_with_placements()? {
                    let Some((toml, version, _)) = repo.get_settings(owner)? else {
                        continue;
                    };
                    let mut doc = parse(&toml)?;
                    let off = effective(Some(&toml), "ui.fields_auto").and_then(|v| v.as_bool())
                        == Some(false);
                    let Some(ui) = doc.get_mut("ui").and_then(|i| i.as_table_like_mut()) else {
                        continue;
                    };
                    if off && !ui.contains_key("fields_reshape") {
                        ui.insert("fields_reshape", toml_edit::value(false));
                        repo.put_settings(owner, &doc.to_string(), version + 1, now())?;
                    }
                }
                repo.meta_set(PIN_RESHAPE_KEY, now())?;
            }
            Ok(pinned)
        })
    }
}
