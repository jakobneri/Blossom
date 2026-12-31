//! Felder der neuen Oberfläche (`[[ui.fields]]`, docs/neu/konfiguration.md): Lesen, Prüfen
//! und Schreiben der Liste. Die Datei bleibt die einzige Quelle; hier steht nur, wie aus ihr
//! eine geprüfte Liste wird und wie eine geprüfte Liste in die Datei zurückkommt.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, TableLike, Value};

use super::tones::parse_color;

/// Technische Obergrenze der Feldanzahl; empfohlen sind bis zu 8.
pub const MAX_FIELDS: usize = 12;
const MAX_ID_LEN: usize = 32;
const MAX_NAME_CHARS: usize = 14;
const KEYS: &[&str] = &[
    "id",
    "name",
    "color",
    "color_dark",
    "text",
    "text_dark",
    "weight_day",
    "weight_evening",
    "auto",
    "lock",
];

/// Farben der Palette in der Reihenfolge, in der sie vergeben werden.
const PALETTE: &[&str] = &[
    "#b4c3d0", "#ff5a36", "#1fa97c", "#b79fff", "#f7bccb", "#ffc629", "#62b4ff", "#bfd941",
    "#d9c39b", "#53cbc8", "#cf8550", "#ff6fb0",
];

/// Ein Feld, wie es in der Einstellungs-Datei steht.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct FieldConfig {
    /// Stabil, ändert sich nie.
    pub id: String,
    pub name: String,
    pub color: String,
    /// Farbe oder `auto`.
    pub color_dark: String,
    pub text: String,
    pub text_dark: String,
    pub weight_day: f64,
    pub weight_evening: f64,
    /// Von Blossom aus dem Inhalt angelegt und nie vom Nutzer geändert: Blossom darf es
    /// wieder entfernen, wenn es leer wird. Jede Änderung durch den Nutzer löscht das Merkmal.
    #[serde(default)]
    pub auto: bool,
    /// „Bleibt so“: Blossom legt dieses Feld weder mit einem anderen zusammen noch löst es
    /// es auf oder teilt es (ADR 0033).
    #[serde(default)]
    pub lock: bool,
}

/// Die fünf Startfelder (`id`, Name, Farbe, Gewicht Tag, Gewicht Abend).
const START: &[(&str, &str, &str, f64, f64)] = &[
    ("privat", "Privat", "#f7bccb", 0.75, 0.9),
    ("gaming", "Gaming", "#b79fff", 0.65, 1.35),
    ("netzwerk", "Netzwerk", "#1fa97c", 0.95, 0.85),
    ("projekte", "Projekte", "#ff5a36", 1.1, 1.25),
    ("arbeit", "Arbeit", "#b4c3d0", 1.55, 0.65),
];

fn field(id: &str, name: &str, color: &str, day: f64, evening: f64) -> FieldConfig {
    FieldConfig {
        id: id.into(),
        name: name.into(),
        color: color.into(),
        color_dark: "auto".into(),
        text: "auto".into(),
        text_dark: "auto".into(),
        weight_day: day,
        weight_evening: evening,
        auto: false,
        lock: false,
    }
}

/// Die Startfelder bestehender Instanzen. Eine neue Instanz hat keine Felder; diese Liste
/// dient nur dazu, Instanzen vor dem Umstieg ihre bisherigen Felder fest in die Datei zu
/// schreiben, und als Vorgabe beim Zurücksetzen von Farbe und Gewicht.
pub fn start_fields() -> Vec<FieldConfig> {
    START
        .iter()
        .map(|&(id, name, color, d, e)| field(id, name, color, d, e))
        .collect()
}

/// Ein von Blossom angelegtes Feld: nächste freie Farbe, Gewicht 1, Merkmal `auto`.
pub(crate) fn new_auto_field(existing: &[FieldConfig], name: &str) -> FieldConfig {
    let ids: Vec<String> = existing.iter().map(|f| f.id.clone()).collect();
    let used: Vec<String> = existing.iter().map(|f| f.color.clone()).collect();
    let mut f = field(&make_id(name, &ids), name, next_color(&used), 1.0, 1.0);
    f.auto = true;
    f
}

/// Ob ein Wort als Feldname taugt: 1 bis 14 Zeichen ohne Steuerzeichen.
pub(crate) fn valid_name(name: &str) -> bool {
    let n = name.trim().chars().count();
    (1..=MAX_NAME_CHARS).contains(&n) && !name.chars().any(char::is_control)
}

/// `id` aus dem Namen: `ä` wird `ae`, der Rest wird `-`, bei Gleichheit `-2`, `-3` …
pub fn make_id(name: &str, taken: &[String]) -> String {
    let mut base = String::new();
    for c in name.to_lowercase().chars() {
        match c {
            'ä' => base.push_str("ae"),
            'ö' => base.push_str("oe"),
            'ü' => base.push_str("ue"),
            'ß' => base.push_str("ss"),
            c if c.is_ascii_alphanumeric() => base.push(c),
            _ if !base.ends_with('-') => base.push('-'),
            _ => {}
        }
    }
    let base = base.trim_matches('-');
    let base: String = base.chars().take(MAX_ID_LEN - 4).collect();
    let base = base.trim_matches('-');
    let base = if base.is_empty() { "feld" } else { base };
    let mut id = base.to_owned();
    let mut n = 2;
    while taken.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Nächste noch nicht benutzte Farbe der Palette.
fn next_color(used: &[String]) -> &'static str {
    PALETTE
        .iter()
        .find(|c| !used.iter().any(|u| u.eq_ignore_ascii_case(c)))
        .unwrap_or(&PALETTE[used.len() % PALETTE.len()])
}

fn value_json(v: &Value) -> Json {
    match v {
        Value::String(s) => Json::from(s.value().as_str()),
        Value::Integer(i) => Json::from(*i.value()),
        Value::Float(f) => Json::from(*f.value()),
        Value::Boolean(b) => Json::from(*b.value()),
        _ => Json::Null,
    }
}

fn table_json(t: &dyn TableLike) -> Map<String, Json> {
    t.iter()
        .map(|(k, item)| {
            let v = item.as_value().map_or(Json::Null, value_json);
            (k.to_owned(), v)
        })
        .collect()
}

/// Die Blöcke von `ui.fields` aus der Datei, ungeprüft. `None`, wenn die Datei keine hat.
fn raw_from_doc(doc: &DocumentMut) -> Option<Vec<Map<String, Json>>> {
    let item = doc.get("ui")?.as_table_like()?.get("fields")?;
    match item {
        Item::ArrayOfTables(a) => Some(a.iter().map(|t| table_json(t)).collect()),
        Item::Value(Value::Array(a)) => Some(
            a.iter()
                .map(|v| match v {
                    Value::InlineTable(t) => table_json(t),
                    _ => Map::new(),
                })
                .collect(),
        ),
        _ => None,
    }
}

/// Prüft die Blöcke. Liefert die Felder, die sich bilden ließen, und alle Probleme.
/// Ein Feld ohne gültigen Namen oder gültige `id` fehlt in der Liste; ein ungültiger
/// anderer Wert wird zum Standard und ist ein Problem.
fn build(raw: &[Map<String, Json>]) -> (Vec<FieldConfig>, Vec<String>) {
    let mut problems = Vec::new();
    let mut out: Vec<FieldConfig> = Vec::new();
    if raw.len() > MAX_FIELDS {
        problems.push(format!(
            "ui.fields: {} fields, at most {MAX_FIELDS} allowed",
            raw.len()
        ));
    }
    for (i, block) in raw.iter().enumerate() {
        let at = format!("ui.fields[{i}]");
        let mut broken = false;
        for key in block.keys().filter(|k| !KEYS.contains(&k.as_str())) {
            problems.push(format!("{at}.{key}: unknown key"));
        }
        let name = match block.get("name") {
            Some(Json::String(s)) => {
                let s = s.trim();
                if s.is_empty()
                    || s.chars().count() > MAX_NAME_CHARS
                    || s.chars().any(char::is_control)
                {
                    problems.push(format!("{at}.name: 1 to {MAX_NAME_CHARS} characters"));
                    broken = true;
                }
                s.to_owned()
            }
            _ => {
                problems.push(format!("{at}.name: required text"));
                broken = true;
                String::new()
            }
        };
        let taken: Vec<String> = out.iter().map(|f| f.id.clone()).collect();
        let id = match block.get("id") {
            None => (!broken).then(|| make_id(&name, &taken)),
            Some(Json::String(s))
                if (1..=MAX_ID_LEN).contains(&s.len())
                    && s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') =>
            {
                Some(s.clone())
            }
            Some(_) => {
                problems.push(format!(
                    "{at}.id: 1 to {MAX_ID_LEN} characters a-z, 0-9 and -"
                ));
                None
            }
        };
        let Some(id) = id.filter(|_| !broken) else {
            continue;
        };
        if out.iter().any(|f| f.id == id) {
            problems.push(format!("{at}.id: `{id}` used twice"));
            continue;
        }
        if out
            .iter()
            .any(|f| f.name.to_lowercase() == name.to_lowercase())
        {
            problems.push(format!("{at}.name: `{name}` used twice"));
            continue;
        }
        let used: Vec<String> = out.iter().map(|f| f.color.clone()).collect();
        let mut color = |key: &str, default: &str, auto: bool| match block.get(key) {
            None => default.to_owned(),
            Some(Json::String(s)) if auto && s == "auto" => "auto".to_owned(),
            Some(Json::String(s)) => parse_color(s).map_or_else(
                || {
                    problems.push(format!(
                        "{at}.{key}: expected a color #rrggbb or oklch(L C H)"
                    ));
                    default.to_owned()
                },
                |_| s.trim().to_ascii_lowercase(),
            ),
            Some(_) => {
                problems.push(format!("{at}.{key}: expected a color"));
                default.to_owned()
            }
        };
        let main = color("color", next_color(&used), false);
        let dark = color("color_dark", "auto", true);
        let text = color("text", "auto", true);
        let text_dark = color("text_dark", "auto", true);
        let auto = match block.get("auto") {
            None => false,
            Some(Json::Bool(b)) => *b,
            Some(_) => {
                problems.push(format!("{at}.auto: expected true or false"));
                false
            }
        };
        let lock = match block.get("lock") {
            None => false,
            Some(Json::Bool(b)) => *b,
            Some(_) => {
                problems.push(format!("{at}.lock: expected true or false"));
                false
            }
        };
        let mut weight = |key: &str| match block.get(key) {
            None => 1.0,
            Some(Json::Number(n)) => match n.as_f64() {
                Some(x) if (0.1..=5.0).contains(&x) => x,
                _ => {
                    problems.push(format!("{at}.{key}: out of range 0.1..=5"));
                    1.0
                }
            },
            Some(_) => {
                problems.push(format!("{at}.{key}: expected a number"));
                1.0
            }
        };
        out.push(FieldConfig {
            id,
            name,
            color: main,
            color_dark: dark,
            text,
            text_dark,
            weight_day: weight("weight_day"),
            weight_evening: weight("weight_evening"),
            auto,
            lock,
        });
    }
    (out, problems)
}

/// Prüft die Liste in der Datei. Leer und ohne Problem, wenn die Datei keine hat.
pub(super) fn problems_in(doc: &DocumentMut) -> Vec<String> {
    raw_from_doc(doc).map_or_else(Vec::new, |raw| build(&raw).1)
}

/// Die Feld-Liste, wenn die Datei eine hat (für den Verlauf der Einstellungen).
pub(super) fn explicit(doc: &DocumentMut) -> Option<Json> {
    let raw = raw_from_doc(doc)?;
    let (mut fields, _) = build(&raw);
    fields.truncate(MAX_FIELDS);
    serde_json::to_value(fields).ok()
}

/// Wirksame Felder: die gültigen aus der Datei. Ohne Liste gibt es keine Felder (eine neue
/// Instanz startet mit 0). Das zweite ist die Liste der Probleme, die beim Lesen nachsichtig
/// zu Warnungen werden.
pub(super) fn effective(doc: &DocumentMut) -> (Vec<FieldConfig>, Vec<String>) {
    let Some(raw) = raw_from_doc(doc) else {
        return (Vec::new(), Vec::new());
    };
    let (mut fields, problems) = build(&raw);
    fields.truncate(MAX_FIELDS);
    (fields, problems)
}

/// Strikt geprüfte Liste aus einer Änderung (JSON), mit ergänzten `id`s.
fn strict(raw: &[Map<String, Json>]) -> std::result::Result<Vec<FieldConfig>, String> {
    let (fields, problems) = build(raw);
    if problems.is_empty() {
        Ok(fields)
    } else {
        Err(problems.join("; "))
    }
}

fn item(fields: &[FieldConfig]) -> Item {
    let mut array = ArrayOfTables::new();
    for f in fields {
        let mut t = Table::new();
        t.insert("id", toml_edit::value(f.id.as_str()));
        t.insert("name", toml_edit::value(f.name.as_str()));
        t.insert("color", toml_edit::value(f.color.as_str()));
        if f.color_dark != "auto" {
            t.insert("color_dark", toml_edit::value(f.color_dark.as_str()));
        }
        if f.text != "auto" {
            t.insert("text", toml_edit::value(f.text.as_str()));
        }
        if f.text_dark != "auto" {
            t.insert("text_dark", toml_edit::value(f.text_dark.as_str()));
        }
        if f.auto {
            t.insert("auto", toml_edit::value(true));
        }
        if f.lock {
            t.insert("lock", toml_edit::value(true));
        }
        t.insert("weight_day", toml_edit::value(f.weight_day));
        t.insert("weight_evening", toml_edit::value(f.weight_evening));
        array.push(t);
    }
    Item::ArrayOfTables(array)
}

/// Schreibt die Liste in die Datei und ersetzt dabei eine vorhandene.
pub(super) fn write(
    doc: &mut DocumentMut,
    fields: &[FieldConfig],
) -> std::result::Result<(), String> {
    if doc.get("ui").is_none() {
        let mut t = Table::new();
        t.set_implicit(true);
        doc.insert("ui", Item::Table(t));
    }
    let ui = doc
        .get_mut("ui")
        .and_then(Item::as_table_like_mut)
        .ok_or("`ui` is a value, not a section")?;
    ui.insert("fields", item(fields));
    Ok(())
}

/// Entfernt die Liste; danach gibt es keine Felder.
pub(super) fn remove(doc: &mut DocumentMut) {
    if let Some(ui) = doc.get_mut("ui").and_then(Item::as_table_like_mut) {
        ui.remove("fields");
    }
}

/// `set "ui.fields": [..]`: ersetzt die Liste.
pub(super) fn set_all(doc: &mut DocumentMut, value: &Json) -> std::result::Result<(), String> {
    let Json::Array(items) = value else {
        return Err("expected a list of fields".into());
    };
    let raw: Vec<Map<String, Json>> = items
        .iter()
        .map(|v| v.as_object().cloned().ok_or("expected a list of fields"))
        .collect::<std::result::Result<_, _>>()?;
    let mut next = strict(&raw)?;
    // `auto` bleibt nur bei Feldern, die der Nutzer in dieser Änderung nicht angefasst hat.
    let before = effective(doc).0;
    for f in next.iter_mut().filter(|f| f.auto) {
        // Das Schloss allein ist keine Änderung am Inhalt des Felds.
        let same = before.iter().find(|o| o.id == f.id).is_some_and(|o| {
            FieldConfig {
                lock: f.lock,
                ..o.clone()
            } == *f
        });
        if !same {
            f.auto = false;
        }
    }
    write(doc, &next)
}

/// `set "ui.fields.<id>.<name>"`: ändert einen Wert; Startfelder werden dabei vollständig
/// in die Datei geschrieben.
pub(super) fn set_one(
    doc: &mut DocumentMut,
    id: &str,
    key: &str,
    value: &Json,
) -> std::result::Result<(), String> {
    if key == "id" {
        return Err("a field id never changes".into());
    }
    if !KEYS.contains(&key) {
        return Err("unknown key".into());
    }
    let (mut fields, _) = effective(doc);
    let at = fields
        .iter()
        .position(|f| f.id == id)
        .ok_or_else(|| format!("no field `{id}`"))?;
    let mut raw: Vec<Map<String, Json>> = fields
        .drain(..)
        .map(|f| match serde_json::to_value(f) {
            Ok(Json::Object(m)) => m,
            _ => Map::new(),
        })
        .collect();
    raw[at].insert(key.to_owned(), value.clone());
    if key != "auto" && key != "lock" {
        raw[at].remove("auto");
    }
    write(doc, &strict(&raw)?)
}

/// `reset "ui.fields.<id>.<name>"`: setzt einen Wert auf den Standard des Felds zurück.
pub(super) fn reset_one(
    doc: &mut DocumentMut,
    id: &str,
    key: &str,
) -> std::result::Result<(), String> {
    let (fields, _) = effective(doc);
    let at = fields
        .iter()
        .position(|f| f.id == id)
        .ok_or_else(|| format!("no field `{id}`"))?;
    let start = START.iter().find(|s| s.0 == id);
    let used: Vec<String> = fields
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != at)
        .map(|(_, f)| f.color.clone())
        .collect();
    let default: Json = match key {
        "name" => start
            .map(|s| Json::from(s.1))
            .ok_or("a name has no default")?,
        "color" => Json::from(start.map_or_else(|| next_color(&used), |s| s.2)),
        "color_dark" | "text" | "text_dark" => Json::from("auto"),
        "weight_day" => Json::from(start.map_or(1.0, |s| s.3)),
        "weight_evening" => Json::from(start.map_or(1.0, |s| s.4)),
        _ => return Err("unknown key".into()),
    };
    set_one(doc, id, key, &default)
}

/// Ergänzt fehlende `id`s in der Datei, damit der Name danach frei änderbar ist.
pub(super) fn fill_ids(doc: &mut DocumentMut) {
    let Some(raw) = raw_from_doc(doc) else { return };
    if raw.iter().all(|b| b.contains_key("id")) {
        return;
    }
    let (fields, _) = build(&raw);
    // Nur wenn alles gültig ist; sonst lehnt die Prüfung die Datei ohnehin ab.
    if fields.len() == raw.len() {
        let _ = write(doc, &fields);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> DocumentMut {
        text.parse().unwrap()
    }

    #[test]
    fn ids_from_names() {
        assert_eq!(make_id("Größe & Ärger", &[]), "groesse-aerger");
        assert_eq!(make_id("Garten", &["garten".into()]), "garten-2");
        assert_eq!(make_id("!!!", &[]), "feld");
        assert!(make_id(&"x".repeat(60), &[]).len() <= MAX_ID_LEN);
    }

    #[test]
    fn no_list_means_no_fields() {
        let (fields, warnings) = effective(&doc("[ui]\nside = \"right\"\n"));
        assert!(fields.is_empty());
        assert!(warnings.is_empty());
    }

    #[test]
    fn auto_marks_generated_fields_and_any_user_change_clears_it() {
        let mut d = doc("");
        let made = new_auto_field(&[], "Garten");
        assert!(made.auto && made.id == "garten");
        write(&mut d, &[made]).unwrap();
        assert!(effective(&d).0[0].auto);
        set_one(&mut d, "garten", "weight_day", &Json::from(2.0)).unwrap();
        assert!(!effective(&d).0[0].auto);
        assert!(!d.to_string().contains("auto"));
    }

    #[test]
    fn replacing_the_list_keeps_auto_only_for_untouched_fields() {
        let mut d = doc("");
        let a = new_auto_field(&[], "Garten");
        let b = new_auto_field(std::slice::from_ref(&a), "Reisen");
        write(&mut d, &[a.clone(), b.clone()]).unwrap();
        let mut renamed = serde_json::to_value(&b).unwrap();
        renamed["name"] = "Urlaub".into();
        let list = Json::Array(vec![serde_json::to_value(&a).unwrap(), renamed]);
        set_all(&mut d, &list).unwrap();
        let (fields, _) = effective(&d);
        assert!(fields[0].auto && !fields[1].auto);
    }

    #[test]
    fn reads_blocks_and_fills_defaults() {
        let d = doc(
            "[[ui.fields]]\nname = \"Reisen\"\ncolor = \"oklch(0.8 0.1 250)\"\n\n[[ui.fields]]\nid = \"garten\"\nname = \"Garten\"\nweight_day = 2\n",
        );
        let (fields, warnings) = effective(&d);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(fields[0].id, "reisen");
        assert_eq!(fields[0].color_dark, "auto");
        assert_eq!(fields[1].weight_day, 2.0);
        assert_eq!(fields[1].color, "#b4c3d0"); // erste Palettenfarbe, die frei ist
    }

    #[test]
    fn collects_all_problems() {
        let d = doc(
            "[[ui.fields]]\nid = \"A\"\nname = \"Eins\"\n\n[[ui.fields]]\nname = \"\"\n\n[[ui.fields]]\nname = \"Drei\"\ncolor = \"rot\"\nweight_day = 9\nfoo = 1\n",
        );
        let problems = problems_in(&d);
        assert_eq!(problems.len(), 5, "{problems:?}");
        // Das nachsichtige Lesen behält, was gültig ist.
        let (fields, _) = effective(&d);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].name, "Drei");
        assert_eq!(fields[0].weight_day, 1.0);
    }

    #[test]
    fn limits() {
        let many: Vec<Json> = (0..13)
            .map(|i| serde_json::json!({ "name": format!("F{i}") }))
            .collect();
        assert!(set_all(&mut doc(""), &Json::Array(many)).is_err());
        let twelve: Vec<Json> = (0..12)
            .map(|i| serde_json::json!({ "name": format!("F{i}") }))
            .collect();
        assert!(set_all(&mut doc(""), &Json::Array(twelve)).is_ok());
        // Null Felder sind erlaubt: Blossom legt sie aus dem Inhalt an.
        assert!(set_all(&mut doc(""), &Json::Array(vec![])).is_ok());
        let twice = serde_json::json!([{ "name": "A" }, { "name": "a" }]);
        assert!(set_all(&mut doc(""), &twice).is_err());
    }

    #[test]
    fn set_one_writes_start_fields_completely() {
        let mut d = doc("");
        write(&mut d, &start_fields()).unwrap();
        set_one(&mut d, "arbeit", "weight_day", &Json::from(2.0)).unwrap();
        let (fields, _) = effective(&d);
        assert_eq!(fields.len(), 5);
        assert_eq!(
            fields.iter().find(|f| f.id == "arbeit").unwrap().weight_day,
            2.0
        );
        assert!(d.to_string().matches("[[ui.fields]]").count() == 5);
        reset_one(&mut d, "arbeit", "weight_day").unwrap();
        assert_eq!(effective(&d).0[4].weight_day, 1.55);
        assert!(set_one(&mut d, "arbeit", "id", &Json::from("x")).is_err());
        assert!(set_one(&mut d, "nope", "name", &Json::from("x")).is_err());
    }

    #[test]
    fn fills_missing_ids_in_the_file() {
        let mut d = doc("[[ui.fields]]\nname = \"Reisen\"\n");
        fill_ids(&mut d);
        assert!(d.to_string().contains("id = \"reisen\""));
    }
}
