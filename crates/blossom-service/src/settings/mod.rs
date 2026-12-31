//! Nutzer-Einstellungen (ADR 0012): eine TOML-Datei je Besitzer, die nur vom Standard
//! abweichende Werte enthält. Webapp, Android und Agenten (MCP) lesen und schreiben
//! dieselbe Datei; Kommentare und Reihenfolge bleiben beim Ändern erhalten.

mod catalog;
mod fields;
pub(crate) mod grow;
mod history;
mod tones;

pub use catalog::{FIELDS, Field, Kind, SECTIONS, SHAPES, Section};
pub use fields::{FieldConfig, MAX_FIELDS, start_fields};
pub(crate) use fields::{new_auto_field, valid_name as valid_field_name};
pub use history::{
    HISTORY_MAX_VALUE_BYTES, HISTORY_RETENTION, SettingChange, SettingsAuthor, SettingsChange,
    SettingsHistory,
};
pub use tones::{FieldColors, FieldTones, field_tones};

use blossom_domain::{Actor, Scope, Source, Timestamp, ValidationError, now};
use blossom_store::EntityKind;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use toml_edit::{DocumentMut, Item, TableLike, Value};

use crate::{Error, Result, Service, audit, error::check_version, require};

/// Größte Einstellungs-Datei.
pub const MAX_SETTINGS_BYTES: usize = 64 * 1024;

/// Inhalt einer neuen (leeren) Datei.
pub const SETTINGS_HEADER: &str = "\
# Blossom-Einstellungen (ADR 0012)
# Hier stehen nur Werte, die vom Standard abweichen. Alle Schlüssel mit Standardwerten,
# Grenzen und Erklärungen: Einstellungsseite oder GET /api/v1/settings/schema.
# Beispiel:
# [graph.physics]
# gravity = 0.1
";

/// Die Einstellungs-Datei mit den daraus wirksamen Werten.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Settings {
    /// Die Datei (TOML): nur abweichende Werte und Kommentare.
    pub toml: String,
    /// 0 = noch nie gespeichert.
    pub version: i64,
    pub updated_at: Option<Timestamp>,
    /// Wirksame Werte aller Schlüssel (Standard + Datei), verschachtelt wie die Schlüssel:
    /// `values.graph.physics.gravity`.
    #[schema(value_type = Object)]
    pub values: Json,
    /// Schlüssel, die die Datei setzt (Rest = Standard).
    pub changed: Vec<String>,
    /// Ignorierte Einträge der gespeicherten Datei (z. B. Schlüssel, die es nicht mehr gibt).
    pub warnings: Vec<String>,
    /// Gespeichert, aber unschön: zu viele Felder, zu wenig Kontrast (docs/neu/konfiguration.md).
    pub hints: Vec<Hint>,
}

/// Ein Hinweis zu einem gespeicherten Wert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Hint {
    /// `many_fields`, `low_contrast`, `similar_colors`, `new_mark_hidden` oder `font_missing`.
    pub code: &'static str,
    /// Betroffenes Feld, wenn es eines gibt.
    pub field: Option<String>,
    pub message: String,
}

const MAX_RECOMMENDED_FIELDS: usize = 8;
const MIN_TEXT_CONTRAST: f64 = 4.5;
const MIN_NEW_MARK_CONTRAST: f64 = 1.3;
const MIN_COLOR_DISTANCE: f64 = 0.06;

fn hints_for(list: &[FieldConfig], values: &Json) -> Vec<Hint> {
    let mut out = Vec::new();
    if list.len() > MAX_RECOMMENDED_FIELDS {
        out.push(Hint {
            code: "many_fields",
            field: None,
            message: format!(
                "{} fields: from {} on, names get tight on a phone",
                list.len(),
                MAX_RECOMMENDED_FIELDS + 1
            ),
        });
    }
    let get = |k: &str| {
        values["ui"]["colors"][k]
            .as_str()
            .and_then(tones::parse_color)
    };
    let calm = values["ui"]["colors"]["calm"].as_f64().unwrap_or(100.0);
    let (new_day, new_dark) = (get("new"), get("new_dark"));
    let mut shown: Vec<(&FieldConfig, tones::FieldTones)> = Vec::new();
    for f in list {
        let t = tones::field_tones(
            &tones::FieldColors {
                color: &f.color,
                color_dark: &f.color_dark,
                text: &f.text,
                text_dark: &f.text_dark,
            },
            calm,
        );
        if tones::contrast(&t.text_day, &t.day) < MIN_TEXT_CONTRAST
            || tones::contrast(&t.text_evening, &t.evening) < MIN_TEXT_CONTRAST
        {
            out.push(Hint {
                code: "low_contrast",
                field: Some(f.id.clone()),
                message: format!("text on `{}` is below contrast {MIN_TEXT_CONTRAST}", f.id),
            });
        }
        let hidden = |mark: &Option<String>, surface: &str| {
            mark.as_deref()
                .is_some_and(|m| tones::contrast(m, surface) < MIN_NEW_MARK_CONTRAST)
        };
        if hidden(&new_day, &t.day) || hidden(&new_dark, &t.evening) {
            out.push(Hint {
                code: "new_mark_hidden",
                field: Some(f.id.clone()),
                message: format!("the mark for new entries is hardly visible on `{}`", f.id),
            });
        }
        shown.push((f, t));
    }
    for (i, (a, ta)) in shown.iter().enumerate() {
        for (b, tb) in &shown[i + 1..] {
            if tones::oklab_distance(&ta.day, &tb.day) < MIN_COLOR_DISTANCE {
                out.push(Hint {
                    code: "similar_colors",
                    field: Some(a.id.clone()),
                    message: format!("`{}` and `{}` look alike", a.id, b.id),
                });
            }
        }
    }
    out
}

/// Änderung: entweder `set`/`reset` (Datei wird gezielt angepasst, Kommentare bleiben)
/// oder `toml` (ganze Datei ersetzen).
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct SettingsPatch {
    /// Erwartete aktuelle Version; bei Abweichung 409 statt Überschreiben.
    pub version: Option<i64>,
    /// Schlüssel → neuer Wert, z. B. `{"graph.physics.gravity": 0.1}`.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub set: Map<String, Json>,
    /// Schlüssel oder ganze Sektionen (z. B. `graph.physics`) auf Standard zurücksetzen;
    /// `*` setzt alles zurück.
    #[serde(default)]
    pub reset: Vec<String>,
    /// Ganze Datei ersetzen (nicht zusammen mit `set`/`reset`).
    pub toml: Option<String>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SettingsSchema {
    pub sections: Vec<SchemaSection>,
    pub fields: Vec<SchemaField>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SchemaSection {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SchemaField {
    pub key: &'static str,
    pub section: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    /// `number`, `integer`, `bool`, `color`, `any_color`, `time`, `curve`, `font`, `palette`, `choice` oder `text`.
    #[serde(rename = "type")]
    pub kind: &'static str,
    #[schema(value_type = Object)]
    pub default: Json,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<&'static [&'static str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_items: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_items: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_len: Option<usize>,
}

impl Service {
    /// Katalog aller Einstellungen. Statisch, braucht nur eine Anmeldung. `neu` nimmt die
    /// Schlüssel der neuen Oberfläche dazu; die alte Einstellungsseite kennt sie nicht.
    pub fn settings_schema(&self, actor: &Actor, neu: bool) -> Result<SettingsSchema> {
        require(actor, Scope::NotesRead)?;
        Ok(schema(neu))
    }

    pub fn get_settings(&self, actor: &Actor) -> Result<Settings> {
        require_settings(actor, Scope::NotesRead)?;
        self.store.read(|repo| {
            let mut s = match repo.get_settings(actor.owner_id)? {
                Some((toml, version, ts)) => view(visible_toml(actor, toml), version, Some(ts)),
                None => view(visible_toml(actor, SETTINGS_HEADER.to_owned()), 0, None),
            };
            font_state(repo, actor.owner_id, &mut s)?;
            Ok(s)
        })
    }

    /// Datei ändern; jede Änderung erzeugt Revision und Audit (`settings.update`).
    pub fn update_settings(&self, actor: &Actor, patch: SettingsPatch) -> Result<Settings> {
        require_settings(actor, Scope::NotesWrite)?;
        let replace = patch.toml.is_some();
        if replace && (!patch.set.is_empty() || !patch.reset.is_empty()) {
            return Err(invalid("either `toml` or `set`/`reset`, not both"));
        }
        if !replace && patch.set.is_empty() && patch.reset.is_empty() {
            return Err(invalid("nothing to change: give `set`, `reset` or `toml`"));
        }
        self.store.write(|repo| {
            let (current, version) = match repo.get_settings(actor.owner_id)? {
                Some((toml, version, _)) => (toml, version),
                None => (SETTINGS_HEADER.to_owned(), 0),
            };
            check_version(patch.version, version)?;
            let next = match &patch.toml {
                Some(text) => {
                    let mut doc = parse(text)?;
                    let problems = analyze(&doc).1;
                    if !problems.is_empty() {
                        return Err(invalid(problems.join("; ")));
                    }
                    fields::fill_ids(&mut doc);
                    doc.to_string()
                }
                None => apply(&current, &patch.set, &patch.reset)?,
            };
            check_fields_change(repo, actor, &current, &next)?;
            check_uploaded_fonts(repo, actor.owner_id, &current, &next)?;
            if fields_in(Some(&current)) != fields_in(Some(&next)) {
                // Neue oder umbenannte Felder: Ableitung für die noch offenen Einträge.
                crate::derive::run(repo, actor, &fields_in(Some(&next)))?;
            }
            if next.len() > MAX_SETTINGS_BYTES {
                return Err(invalid(format!(
                    "settings file larger than {MAX_SETTINGS_BYTES} bytes"
                )));
            }
            let version = version + 1;
            let ts = now();
            repo.put_settings(actor.owner_id, &next, version, ts)?;
            audit::record(
                repo,
                actor,
                EntityKind::Settings,
                actor.owner_id,
                version,
                &serde_json::json!({ "toml": next }),
                "update",
                ts,
            )?;
            let mut s = view(visible_toml(actor, next), version, Some(ts));
            font_state(repo, actor.owner_id, &mut s)?;
            Ok(s)
        })
    }
}

/// Felder legt nur der Nutzer an, ändert und entfernt sie (ADR 0026); ein Feld mit Themen
/// oder Einträgen bleibt, für jeden Weg, auch beim Ersetzen der ganzen Datei.
fn check_fields_change(
    repo: &blossom_store::Repo<'_>,
    actor: &Actor,
    before: &str,
    after: &str,
) -> Result<()> {
    let list = |text: &str| parse(text).map(|d| fields::effective(&d).0);
    let (old, new) = (list(before)?, list(after)?);
    // Die Schalter für Wachsen und Umbau stellt nur der Nutzer um; verglichen werden die
    // wirksamen Werte, damit `set`, `reset` und das Ersetzen der Datei gleich behandelt werden.
    let switch = |text: &str, key: &str| {
        effective(Some(text), key)
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    };
    for key in ["ui.fields_auto", "ui.fields_reshape"] {
        if actor.source == Source::Agent && switch(before, key) != switch(after, key) {
            return Err(Error::UserOnly);
        }
    }
    if old == new {
        return Ok(());
    }
    if actor.source == Source::Agent {
        return Err(Error::UserOnly);
    }
    for gone in old.iter().filter(|o| !new.iter().any(|n| n.id == o.id)) {
        let (topics, entries) = repo.field_usage(actor.workspace_id(), &gone.id)?;
        if topics > 0 || entries > 0 {
            return Err(Error::FieldNotEmpty {
                field: gone.id.clone(),
                topics,
                entries,
            });
        }
    }
    Ok(())
}

/// Scope und das Recht `settings`. Die Rechte `read` und `save` gelten hier nicht:
/// Ein Agent darf Einstellungen auch ohne Einträge zu lesen ändern, und umgekehrt.
fn require_settings(actor: &Actor, scope: Scope) -> Result<()> {
    if !actor.has_scope(scope) {
        return Err(Error::Forbidden(scope));
    }
    crate::require_right(actor, blossom_domain::Right::Settings)
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(ValidationError::new("settings", message))
}

fn parse(text: &str) -> Result<DocumentMut> {
    if text.len() > MAX_SETTINGS_BYTES {
        return Err(invalid(format!(
            "settings file larger than {MAX_SETTINGS_BYTES} bytes"
        )));
    }
    text.parse::<DocumentMut>()
        .map_err(|e| invalid(format!("TOML: {}", e.to_string().trim())))
}

const FONT_KEYS: [&str; 3] = ["ui.fonts.heading", "ui.fonts.body", "ui.fonts.code"];

fn upload_id(value: &Json) -> Option<Option<blossom_domain::Id>> {
    let rest = value.as_str()?.strip_prefix("upload:")?;
    Some(rest.parse::<blossom_domain::Id>().ok())
}

/// Gibt es die Schrift (ID gültig und dem Nutzer gehörend)? Datenbankfehler gehen nach oben.
fn font_exists(
    repo: &blossom_store::Repo<'_>,
    owner: blossom_domain::Id,
    id: Option<blossom_domain::Id>,
) -> Result<bool> {
    match id {
        Some(id) => Ok(repo.font_exists(owner, id)?),
        None => Ok(false),
    }
}

fn font_value<'a>(values: &'a Json, key: &str) -> &'a Json {
    key.split('.').fold(values, |v, part| &v[part])
}

/// Eine neu gewählte hochgeladene Schrift muss dem Nutzer gehören (sonst 422).
fn check_uploaded_fonts(
    repo: &blossom_store::Repo<'_>,
    owner: blossom_domain::Id,
    before: &str,
    after: &str,
) -> Result<()> {
    let (old, new) = (
        view(before.to_owned(), 0, None),
        view(after.to_owned(), 0, None),
    );
    for key in FONT_KEYS {
        let value = font_value(&new.values, key);
        if value == font_value(&old.values, key) {
            continue;
        }
        if let Some(id) = upload_id(value)
            && !font_exists(repo, owner, id)?
        {
            return Err(invalid(format!(
                "{key}: unknown font `{}`",
                value.as_str().unwrap_or("")
            )));
        }
    }
    Ok(())
}

/// Eine gelöschte Schrift fällt beim Lesen auf den Standard zurück; `font_missing` sagt es.
fn font_state(
    repo: &blossom_store::Repo<'_>,
    owner: blossom_domain::Id,
    s: &mut Settings,
) -> Result<()> {
    for key in FONT_KEYS {
        let Some(id) = upload_id(font_value(&s.values, key)) else {
            continue;
        };
        if font_exists(repo, owner, id)? {
            continue;
        }
        let Some(field) = FIELDS.iter().find(|f| f.key == key) else {
            continue;
        };
        insert_nested(
            s.values.as_object_mut().ok_or_else(|| invalid("values"))?,
            key,
            default_json(&field.kind),
        );
        s.hints.push(Hint {
            code: "font_missing",
            field: Some(key.to_owned()),
            message: format!("the chosen font for `{key}` was deleted: using the default"),
        });
    }
    Ok(())
}

/// Für einen eingeschränkten Agenten bleiben von `ui.fields` nur die sichtbaren Felder.
fn visible_toml(actor: &Actor, toml: String) -> String {
    if !crate::visibility::restricted(actor) {
        return toml;
    }
    let Ok(mut doc) = parse(&toml) else {
        return toml;
    };
    let all = fields::effective(&doc).0;
    let ids: Vec<String> = all.iter().map(|f| f.id.clone()).collect();
    let Some(v) = crate::visibility::visible_for(actor, &ids) else {
        return toml;
    };
    let shown: Vec<_> = all
        .into_iter()
        .filter(|f| v.fields.contains(&f.id))
        .collect();
    match fields::write(&mut doc, &shown) {
        Ok(()) => doc.to_string(),
        Err(_) => toml,
    }
}

fn view(toml: String, version: i64, updated_at: Option<Timestamp>) -> Settings {
    let (set, warnings) = match parse(&toml) {
        Ok(doc) => analyze(&doc),
        Err(e) => (Vec::new(), vec![e.to_string()]),
    };
    let mut changed: Vec<String> = set.iter().map(|(k, _)| (*k).to_owned()).collect();
    let mut values = Map::new();
    let list = match parse(&toml) {
        Ok(doc) => {
            let has_list = doc
                .get("ui")
                .and_then(Item::as_table_like)
                .is_some_and(|ui| ui.contains_key("fields"));
            if has_list {
                changed.push("ui.fields".to_owned());
            }
            fields::effective(&doc).0
        }
        Err(_) => Vec::new(),
    };
    insert_nested(
        &mut values,
        "ui.fields",
        serde_json::to_value(&list).unwrap_or(Json::Null),
    );
    for f in FIELDS {
        let v = set
            .iter()
            .find(|(k, _)| *k == f.key)
            .map_or_else(|| default_json(&f.kind), |(_, v)| v.clone());
        insert_nested(&mut values, f.key, v);
    }
    let values = Json::Object(values);
    let hints = hints_for(&list, &values);
    Settings {
        toml,
        version,
        updated_at,
        values,
        changed,
        warnings,
        hints,
    }
}

/// Wirksame Felder aus einer gespeicherten Datei; ohne Datei oder ohne Liste keine.
pub(crate) fn fields_in(toml: Option<&str>) -> Vec<FieldConfig> {
    toml.and_then(|t| parse(t).ok())
        .map_or_else(Vec::new, |doc| fields::effective(&doc).0)
}

/// Wirksamer Wert eines Schlüssels: aus der gespeicherten Datei, sonst der Standard.
pub(crate) fn effective(toml: Option<&str>, key: &str) -> Option<Json> {
    let field = FIELDS.iter().find(|f| f.key == key)?;
    toml.and_then(|t| parse(t).ok())
        .and_then(|doc| analyze(&doc).0.into_iter().find(|(k, _)| *k == key))
        .map(|(_, v)| v)
        .or_else(|| Some(default_json(&field.kind)))
}

fn insert_nested(root: &mut Map<String, Json>, key: &str, v: Json) {
    let mut segs = key.split('.').peekable();
    let mut cur = root;
    while let Some(seg) = segs.next() {
        if segs.peek().is_none() {
            cur.insert(seg.to_owned(), v);
            return;
        }
        let next = cur
            .entry(seg.to_owned())
            .or_insert_with(|| Json::Object(Map::new()));
        let Json::Object(m) = next else { return };
        cur = m;
    }
}

/// Gültige Werte der Datei (Schlüssel → JSON) und alle Probleme.
fn analyze(doc: &DocumentMut) -> (Vec<(&'static str, Json)>, Vec<String>) {
    let mut leaves = Vec::new();
    let mut problems = Vec::new();
    collect(doc.as_table(), "", &mut leaves, &mut problems);
    problems.extend(fields::problems_in(doc));
    let mut set = Vec::new();
    for (key, value) in leaves {
        if key == "ui.fields" {
            continue; // Liste aus Blöcken, siehe `fields`
        }
        match catalog::field(&key) {
            Some(f) => match check(&f.kind, value) {
                Ok(v) => set.push((f.key, v)),
                Err(e) => problems.push(format!("{key}: {e}")),
            },
            None => problems.push(format!("{key}: unknown key")),
        }
    }
    (set, problems)
}

fn collect<'a>(
    table: &'a dyn TableLike,
    prefix: &str,
    out: &mut Vec<(String, &'a Value)>,
    problems: &mut Vec<String>,
) {
    for (k, item) in table.iter() {
        let key = if prefix.is_empty() {
            k.to_owned()
        } else {
            format!("{prefix}.{k}")
        };
        match item {
            Item::Value(Value::InlineTable(t)) => collect(t, &key, out, problems),
            Item::Value(v) => out.push((key, v)),
            Item::Table(t) => collect(t, &key, out, problems),
            Item::ArrayOfTables(_) if key == "ui.fields" => {}
            Item::ArrayOfTables(_) => problems.push(format!("{key}: arrays of tables not allowed")),
            Item::None => {}
        }
    }
}

/// Prüft einen TOML-Wert gegen seine Art und liefert ihn als JSON.
fn check(kind: &Kind, v: &Value) -> std::result::Result<Json, String> {
    match *kind {
        Kind::Number { min, max, .. } => {
            let n = match v {
                Value::Float(x) => *x.value(),
                Value::Integer(x) => *x.value() as f64,
                _ => return Err("expected a number".into()),
            };
            if !n.is_finite() || n < min || n > max {
                return Err(format!("{n} out of range {min}..={max}"));
            }
            Ok(Json::from(n))
        }
        Kind::Integer { min, max, .. } => {
            let Value::Integer(x) = v else {
                return Err("expected an integer".into());
            };
            let n = *x.value();
            if n < min || n > max {
                return Err(format!("{n} out of range {min}..={max}"));
            }
            Ok(Json::from(n))
        }
        Kind::Bool(_) => match v {
            Value::Boolean(b) => Ok(Json::from(*b.value())),
            _ => Err("expected true or false".into()),
        },
        Kind::Color(_) => color(v),
        Kind::AnyColor(_) => any_color(v),
        Kind::Time(_) => time(v),
        Kind::Curve(_) => curve(v),
        Kind::FontRef { options, .. } => font_ref(v, options),
        Kind::Palette {
            min_items,
            max_items,
            ..
        } => {
            let Value::Array(a) = v else {
                return Err("expected a list of colors".into());
            };
            if !(min_items..=max_items).contains(&a.len()) {
                return Err(format!("needs {min_items} to {max_items} colors"));
            }
            a.iter().map(color).collect::<std::result::Result<_, _>>()
        }
        Kind::Choice { options, .. } => match v {
            Value::String(s) if options.contains(&s.value().as_str()) => {
                Ok(Json::from(s.value().as_str()))
            }
            _ => Err(format!("expected one of {}", options.join(", "))),
        },
        Kind::Text { max_len, .. } => {
            let Value::String(s) = v else {
                return Err("expected a string".into());
            };
            let s = s.value();
            if s.len() > max_len || s.chars().any(char::is_control) {
                return Err(format!(
                    "at most {max_len} characters, no control characters"
                ));
            }
            Ok(Json::from(s.as_str()))
        }
    }
}

/// `#rrggbb` oder `oklch(L C H)`.
pub(crate) fn is_any_color(s: &str) -> bool {
    if is_color(s) && s.len() == 7 {
        return true;
    }
    let Some(inner) = s.strip_prefix("oklch(").and_then(|r| r.strip_suffix(')')) else {
        return false;
    };
    let parts: Vec<&str> = inner.split_whitespace().collect();
    let [l, c, h] = parts.as_slice() else {
        return false;
    };
    let num = |t: &str, pct: bool| -> Option<f64> {
        match t.strip_suffix('%') {
            Some(p) if pct => p.parse::<f64>().ok().map(|x| x / 100.0),
            Some(_) => None,
            None => t.parse::<f64>().ok(),
        }
    };
    matches!(num(l, true), Some(x) if (0.0..=1.0).contains(&x))
        && matches!(num(c, false), Some(x) if (0.0..=0.4).contains(&x))
        && matches!(num(h, false), Some(x) if (0.0..=360.0).contains(&x))
}

fn any_color(v: &Value) -> std::result::Result<Json, String> {
    match v {
        Value::String(s) if is_any_color(s.value()) => {
            Ok(Json::from(s.value().to_ascii_lowercase()))
        }
        _ => Err("expected a color #rrggbb or oklch(L C H)".into()),
    }
}

fn is_time(s: &str) -> bool {
    let Some((h, m)) = s.split_once(':') else {
        return false;
    };
    h.len() == 2
        && m.len() == 2
        && matches!(h.parse::<u8>(), Ok(h) if h < 24)
        && matches!(m.parse::<u8>(), Ok(m) if m < 60)
}

fn time(v: &Value) -> std::result::Result<Json, String> {
    match v {
        Value::String(s) if is_time(s.value()) => Ok(Json::from(s.value().as_str())),
        _ => Err("expected a time HH:MM".into()),
    }
}

fn curve(v: &Value) -> std::result::Result<Json, String> {
    let Value::Array(a) = v else {
        return Err("expected four numbers".into());
    };
    let nums: Vec<f64> = a
        .iter()
        .map(|x| match x {
            Value::Float(f) => Some(*f.value()),
            Value::Integer(i) => Some(*i.value() as f64),
            _ => None,
        })
        .collect::<Option<_>>()
        .ok_or("expected four numbers")?;
    curve_ok(&nums)?;
    Ok(Json::from(nums))
}

fn curve_ok(n: &[f64]) -> std::result::Result<(), String> {
    let [x1, y1, x2, y2] = n else {
        return Err("expected four numbers".into());
    };
    if ![x1, x2].iter().all(|x| (0.0..=1.0).contains(*x))
        || ![y1, y2].iter().all(|y| (-1.0..=2.0).contains(*y))
    {
        return Err("x must be 0..=1 and y -1..=2".into());
    }
    Ok(())
}

fn font_ref(v: &Value, options: &[&str]) -> std::result::Result<Json, String> {
    match v {
        Value::String(s) => {
            let s = s.value();
            let upload = s.strip_prefix("upload:").is_some_and(|id| {
                !id.is_empty()
                    && id.len() <= 40
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
            if options.contains(&s.as_str()) || upload {
                Ok(Json::from(s.as_str()))
            } else {
                Err(format!(
                    "expected one of {} or upload:<id>",
                    options.join(", ")
                ))
            }
        }
        _ => Err("expected a string".into()),
    }
}

fn color(v: &Value) -> std::result::Result<Json, String> {
    match v {
        Value::String(s) if is_color(s.value()) => Ok(Json::from(s.value().to_ascii_lowercase())),
        _ => Err("expected a color #rrggbb or #rrggbbaa".into()),
    }
}

pub(crate) fn is_color(s: &str) -> bool {
    (s.len() == 7 || s.len() == 9)
        && s.starts_with('#')
        && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn default_json(kind: &Kind) -> Json {
    match *kind {
        Kind::Number { default, .. } => Json::from(default),
        Kind::Integer { default, .. } => Json::from(default),
        Kind::Bool(b) => Json::from(b),
        Kind::Color(c) | Kind::AnyColor(c) | Kind::Time(c) => Json::from(c),
        Kind::Curve(c) => Json::from(c.to_vec()),
        Kind::FontRef { default, .. } => Json::from(default),
        Kind::Palette { default, .. } => Json::from(default.to_vec()),
        Kind::Choice { default, .. } => Json::from(default),
        Kind::Text { default, .. } => Json::from(default),
    }
}

/// JSON-Wert aus einer Änderung in einen TOML-Wert der passenden Art.
fn to_toml(kind: &Kind, v: &Json) -> std::result::Result<Value, String> {
    let value = match (kind, v) {
        (Kind::Integer { .. }, Json::Number(n)) => match n.as_i64() {
            Some(i) => Value::from(i),
            None => match n.as_f64() {
                Some(x) if x.fract() == 0.0 && x.abs() < 9.0e15 => Value::from(x as i64),
                _ => return Err("expected an integer".into()),
            },
        },
        (Kind::Number { .. }, Json::Number(n)) => match n.as_f64() {
            Some(x) => Value::from(x),
            None => return Err("expected a number".into()),
        },
        (Kind::Bool(_), Json::Bool(b)) => Value::from(*b),
        (
            Kind::Color(_)
            | Kind::AnyColor(_)
            | Kind::Time(_)
            | Kind::FontRef { .. }
            | Kind::Choice { .. }
            | Kind::Text { .. },
            Json::String(s),
        ) => Value::from(s.as_str()),
        (Kind::Curve(_), Json::Array(a)) => {
            let nums: Vec<f64> = a
                .iter()
                .map(Json::as_f64)
                .collect::<Option<_>>()
                .ok_or("expected four numbers")?;
            curve_ok(&nums)?;
            Value::Array(nums.into_iter().collect())
        }
        (Kind::Palette { .. }, Json::Array(a)) => {
            let mut arr = toml_edit::Array::new();
            for c in a {
                match c {
                    Json::String(s) => arr.push(s.as_str()),
                    _ => return Err("expected a list of colors".into()),
                }
            }
            Value::Array(arr)
        }
        _ => return Err("wrong type".into()),
    };
    // Über `check` normalisieren (z. B. Farben klein).
    let normalized = check(kind, &value)?;
    Ok(match (kind, normalized) {
        (Kind::Color(_) | Kind::AnyColor(_), Json::String(s)) => Value::from(s),
        (Kind::Palette { .. }, Json::Array(a)) => {
            Value::Array(a.iter().filter_map(Json::as_str).collect())
        }
        _ => value,
    })
}

/// Wendet `set`/`reset` auf die Datei an; Kommentare und Reihenfolge bleiben.
fn apply(current: &str, set: &Map<String, Json>, reset: &[String]) -> Result<String> {
    // Eine kaputte gespeicherte Datei (nur per Hand möglich) wird nicht stillschweigend verworfen.
    let mut doc = parse(current)?;
    let mut problems = Vec::new();
    for key in reset {
        let key = key.trim();
        if key == "*" {
            doc = parse(SETTINGS_HEADER)?;
        } else if key == "ui.fields" {
            fields::remove(&mut doc);
        } else if let Some((id, name)) = key
            .strip_prefix("ui.fields.")
            .and_then(|r| r.split_once('.'))
        {
            if let Err(e) = fields::reset_one(&mut doc, id, name) {
                problems.push(format!("{key}: {e}"));
            }
        } else if catalog::field(key).is_some()
            || FIELDS.iter().any(|f| f.key.starts_with(&format!("{key}.")))
        {
            remove_path(&mut doc, key);
        } else {
            problems.push(format!("{key}: unknown key or section"));
        }
    }
    for (key, v) in set {
        if key == "ui.fields" {
            if let Err(e) = fields::set_all(&mut doc, v) {
                problems.push(format!("{key}: {e}"));
            }
            continue;
        }
        if let Some((id, name)) = key
            .strip_prefix("ui.fields.")
            .and_then(|r| r.split_once('.'))
        {
            if let Err(e) = fields::set_one(&mut doc, id, name, v) {
                problems.push(format!("{key}: {e}"));
            }
            continue;
        }
        let Some(f) = catalog::field(key) else {
            problems.push(format!("{key}: unknown key"));
            continue;
        };
        match to_toml(&f.kind, v) {
            Ok(value) => {
                if let Err(e) = set_path(&mut doc, f.key, value) {
                    problems.push(format!("{key}: {e}"));
                }
            }
            Err(e) => problems.push(format!("{key}: {e}")),
        }
    }
    if !problems.is_empty() {
        return Err(invalid(problems.join("; ")));
    }
    prune(doc.as_table_mut());
    Ok(doc.to_string())
}

fn set_path(doc: &mut DocumentMut, key: &str, value: Value) -> std::result::Result<(), String> {
    let segs: Vec<&str> = key.split('.').collect();
    let (last, parents) = segs.split_last().expect("key not empty");
    let mut table: &mut dyn TableLike = doc.as_table_mut();
    for seg in parents {
        if table.get(seg).is_none() {
            let mut t = toml_edit::Table::new();
            t.set_implicit(true);
            table.insert(seg, Item::Table(t));
        }
        table = table
            .get_mut(seg)
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| format!("`{seg}` is a value, not a section"))?;
    }
    match table.get_mut(last) {
        Some(Item::Value(old)) => {
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        Some(Item::Table(_) | Item::ArrayOfTables(_)) => {
            return Err(format!("`{last}` is a section, not a value"));
        }
        _ => {
            table.insert(last, Item::Value(value));
        }
    }
    Ok(())
}

fn remove_path(doc: &mut DocumentMut, key: &str) {
    let segs: Vec<&str> = key.split('.').collect();
    let (last, parents) = segs.split_last().expect("key not empty");
    let mut table: &mut dyn TableLike = doc.as_table_mut();
    for seg in parents {
        match table.get_mut(seg).and_then(Item::as_table_like_mut) {
            Some(t) => table = t,
            None => return,
        }
    }
    table.remove(last);
}

/// Entfernt leere Abschnitte, damit nach einem Zurücksetzen keine leeren `[a.b]` stehen bleiben.
fn prune(table: &mut dyn TableLike) {
    let keys: Vec<String> = table.iter().map(|(k, _)| k.to_owned()).collect();
    for k in keys {
        let empty = match table.get_mut(&k).and_then(Item::as_table_like_mut) {
            Some(t) => {
                prune(t);
                t.is_empty()
            }
            None => false,
        };
        if empty {
            table.remove(&k);
        }
    }
}

fn schema(neu: bool) -> SettingsSchema {
    let visible = |f: &&Field| neu || !f.neu;
    SettingsSchema {
        sections: SECTIONS
            .iter()
            .filter(|s| {
                FIELDS
                    .iter()
                    .filter(visible)
                    .any(|f| catalog::section_of(f.key) == s.key)
            })
            .map(|s| SchemaSection {
                key: s.key,
                label: s.label,
                help: s.help,
            })
            .collect(),
        fields: FIELDS
            .iter()
            .filter(visible)
            .map(|f| {
                let mut out = SchemaField {
                    key: f.key,
                    section: catalog::section_of(f.key),
                    label: f.label,
                    help: f.help,
                    kind: "",
                    default: default_json(&f.kind),
                    min: None,
                    max: None,
                    step: None,
                    options: None,
                    min_items: None,
                    max_items: None,
                    max_len: None,
                };
                match f.kind {
                    Kind::Number { min, max, step, .. } => {
                        out.kind = "number";
                        out.min = Some(min);
                        out.max = Some(max);
                        out.step = Some(step);
                    }
                    Kind::Integer { min, max, .. } => {
                        out.kind = "integer";
                        out.min = Some(min as f64);
                        out.max = Some(max as f64);
                        out.step = Some(1.0);
                    }
                    Kind::Bool(_) => out.kind = "bool",
                    Kind::Color(_) => out.kind = "color",
                    Kind::AnyColor(_) => out.kind = "any_color",
                    Kind::Time(_) => out.kind = "time",
                    Kind::Curve(_) => out.kind = "curve",
                    Kind::FontRef { options, .. } => {
                        out.kind = "font";
                        out.options = Some(options);
                    }
                    Kind::Palette {
                        min_items,
                        max_items,
                        ..
                    } => {
                        out.kind = "palette";
                        out.min_items = Some(min_items);
                        out.max_items = Some(max_items);
                    }
                    Kind::Choice { options, .. } => {
                        out.kind = "choice";
                        out.options = Some(options);
                    }
                    Kind::Text { max_len, .. } => {
                        out.kind = "text";
                        out.max_len = Some(max_len);
                    }
                }
                out
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(pairs: &[(&str, Json)]) -> Map<String, Json> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    }

    #[test]
    fn defaults_without_file() {
        let s = view(SETTINGS_HEADER.to_owned(), 0, None);
        assert!(s.changed.is_empty() && s.warnings.is_empty());
        assert_eq!(s.values["graph"]["physics"]["gravity"], 0.06);
        assert_eq!(s.values["graph"]["colors"]["topics"][0], "#f28db2");
        assert_eq!(s.values["editor"]["autosave_ms"], 800);
    }

    #[test]
    fn schema_hides_new_interface_keys_by_default() {
        let keys = |neu| schema(neu).fields.iter().map(|f| f.key).collect::<Vec<_>>();
        let has_section = |neu| schema(neu).sections.iter().any(|s| s.key == "ui");
        assert!(!keys(false).contains(&"ui.side") && !has_section(false));
        assert!(keys(true).contains(&"ui.side") && has_section(true));
        let s = view(SETTINGS_HEADER.to_owned(), 0, None);
        assert_eq!(s.values["ui"]["side"], "right");
    }

    #[test]
    fn set_keeps_comments_and_reset_prunes() {
        let start = "# meine Datei\n[graph.physics]\n# straffer\nelasticity = 0.5 # Feder\n";
        let out = apply(
            start,
            &set(&[
                ("graph.physics.elasticity", Json::from(0.7)),
                ("graph.colors.muted", Json::from("#AABBCC")),
                ("graph.labels.font_weight", Json::from(700.0)),
            ]),
            &[],
        )
        .unwrap();
        assert!(out.contains("# meine Datei"), "{out}");
        assert!(out.contains("# straffer"), "{out}");
        assert!(out.contains("elasticity = 0.7 # Feder"), "{out}");
        assert!(out.contains("[graph.colors]\nmuted = \"#aabbcc\""), "{out}");
        assert!(!out.contains("[graph]\n"), "{out}");
        let s = view(out.clone(), 1, None);
        assert_eq!(s.values["graph"]["physics"]["elasticity"], 0.7);
        assert_eq!(s.values["graph"]["labels"]["font_weight"], 700);
        assert_eq!(s.changed.len(), 3);

        let out = apply(
            &out,
            &Map::new(),
            &["graph.colors".into(), "graph.labels.font_weight".into()],
        )
        .unwrap();
        assert!(!out.contains("graph.colors"), "{out}");
        assert!(!out.contains("[graph.labels]"), "{out}");
        assert!(out.contains("elasticity"), "{out}");
        let out = apply(&out, &Map::new(), &["*".into()]).unwrap();
        assert_eq!(out, SETTINGS_HEADER);
    }

    #[test]
    fn rejects_bad_values() {
        for (k, v) in [
            ("graph.physics.gravity", Json::from(5.0)),
            ("graph.physics.gravity", Json::from("viel")),
            ("graph.nodes.color", Json::from("pink")),
            ("graph.shapes.note", Json::from("star")),
            ("graph.colors.topics", Json::from(Vec::<String>::new())),
            ("graph.clouds.max_puffs", Json::from(1.5)),
            ("graph.nope", Json::from(1)),
        ] {
            assert!(
                apply(SETTINGS_HEADER, &set(&[(k, v.clone())]), &[]).is_err(),
                "{k} = {v}"
            );
        }
        assert!(apply(SETTINGS_HEADER, &Map::new(), &["graph.nix".into()]).is_err());
    }

    #[test]
    fn analyze_reports_unknown_and_invalid() {
        let doc = parse("graph = { physics = { gravity = 2.0, foo = 1 } }\n[ui.colors]\ntext = \"#fff\"\naccent = \"#ffffff80\"\n").unwrap();
        let (set, problems) = analyze(&doc);
        assert_eq!(set.len(), 1, "{set:?}");
        assert_eq!(problems.len(), 3, "{problems:?}");
        let s = view("x = [".into(), 3, None);
        assert_eq!(s.warnings.len(), 1);
        assert_eq!(s.values["graph"]["physics"]["gravity"], 0.06);
    }

    #[test]
    fn leftover_neu_enabled_only_warns() {
        let s = view(
            format!("{SETTINGS_HEADER}[ui]\nneu_enabled = false\nside = \"left\"\n"),
            1,
            None,
        );
        assert_eq!(s.values["ui"]["side"], "left");
        assert!(s.values["ui"].get("neu_enabled").is_none());
    }

    #[test]
    fn new_interface_keys_are_validated() {
        let ok = |k: &str, v: Json| apply(SETTINGS_HEADER, &set(&[(k, v)]), &[]).is_ok();
        assert!(ok("ui.colors.dot", Json::from("oklch(70% 0.1 200)")));
        assert!(ok("ui.colors.dot", Json::from("#112233")));
        assert!(!ok("ui.colors.dot", Json::from("oklch(2 0.1 200)")));
        assert!(!ok("ui.colors.dot", Json::from("red")));
        assert!(ok(
            "ui.motion.open.curve",
            serde_json::json!([0.34, 1.56, 0.64, 1])
        ));
        assert!(!ok(
            "ui.motion.open.curve",
            serde_json::json!([1.2, 0, 0, 1])
        ));
        assert!(!ok("ui.motion.open.curve", serde_json::json!([0, 0, 1])));
        assert!(ok("ui.motion.open.duration_ms", Json::from(800)));
        assert!(!ok("ui.motion.open.duration_ms", Json::from(4000)));
        assert!(ok("ui.time.day_from", Json::from("06:30")));
        assert!(!ok("ui.time.day_from", Json::from("25:00")));
        assert!(ok("ui.fonts.body", Json::from("upload:abc-1")));
        assert!(!ok("ui.fonts.body", Json::from("comic-sans")));
        assert!(ok("ui.filing.mode", Json::from("ask")));
        assert!(!ok("ui.filing.mode", Json::from("never")));
        let v = view(SETTINGS_HEADER.to_owned(), 0, None);
        assert_eq!(v.values["ui"]["motion"]["open"]["duration_ms"], 640);
        assert_eq!(v.values["ui"]["fonts"]["size"], 18);
    }

    #[test]
    fn hints_name_problems_but_do_not_block() {
        let v = view(SETTINGS_HEADER.to_owned(), 0, None);
        assert!(v.hints.is_empty(), "{:?}", v.hints);
        // Zwei fast gleiche Felder und eine Markierung, die auf hellen Flächen verschwindet.
        let out = apply(
            SETTINGS_HEADER,
            &set(&[
                (
                    "ui.fields",
                    serde_json::json!([
                        {"name": "Eins", "color": "#ff5a36"},
                        {"name": "Zwei", "color": "#ff5a37"}
                    ]),
                ),
                ("ui.colors.new", Json::from("#ffffff")),
            ]),
            &[],
        )
        .unwrap();
        let v = view(out, 1, None);
        let codes: Vec<_> = v.hints.iter().map(|h| h.code).collect();
        assert!(codes.contains(&"similar_colors"), "{codes:?}");
        // Mehr als acht Felder.
        let many: Vec<Json> = (0..9)
            .map(|i| serde_json::json!({"name": format!("F{i}"), "color": format!("#{:02x}8040", 40 + i * 20)}))
            .collect();
        let out = apply(
            SETTINGS_HEADER,
            &set(&[("ui.fields", Json::from(many))]),
            &[],
        )
        .unwrap();
        assert!(
            view(out, 1, None)
                .hints
                .iter()
                .any(|h| h.code == "many_fields")
        );
    }
}
