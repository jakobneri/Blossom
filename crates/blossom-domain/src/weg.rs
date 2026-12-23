//! „Wege“: Abläufe im Code in Alltagssprache (ADR 0027).
//!
//! Eine Weg-Datei beschreibt Schritte mit Datei und Symbol. Zeile, Signatur und
//! Doku kommen zur Laufzeit aus dem Code-Graphen, damit nichts veraltet.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::ValidationError;

pub const WEG_COLORS: [&str; 5] = ["arbeit", "projekte", "netzwerk", "gaming", "privat"];
pub const MAX_WEG_STEPS: usize = 30;
const MAX_TEXT_LEN: usize = 400;

/// Ein Schritt in einer Weg-Datei. Ohne `file` und `symbol` ist `gap` Pflicht
/// (Stelle außerhalb des Codes, z. B. Browser).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WegStepDef {
    pub title: String,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub symbol: Option<String>,
    /// Zusatz in Alltagssprache; ergänzt die Doku aus dem Code.
    #[serde(default)]
    pub note: Option<String>,
    /// Bekannte Lücke: was sich nicht aus dem Code belegen lässt.
    #[serde(default)]
    pub gap: Option<String>,
    #[serde(default)]
    #[schema(no_recursion)]
    pub branches: Vec<WegBranchDef>,
}

/// Abzweigung, z. B. „Wenn kein Netz da ist“. Nur eine Ebene tief.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WegBranchDef {
    pub label: String,
    pub steps: Vec<WegStepDef>,
}

/// Inhalt einer Weg-Datei.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WegDef {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub color: String,
    /// Name des Code-Graphen (ohne Beachtung der Groß-/Kleinschreibung).
    pub graph: String,
    pub steps: Vec<WegStepDef>,
}

fn text(field: &'static str, s: &str) -> Result<(), ValidationError> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > MAX_TEXT_LEN || t.chars().any(char::is_control) {
        return Err(ValidationError::new(field, format!("invalid {field}")));
    }
    Ok(())
}

fn validate_step(s: &WegStepDef, allow_branches: bool) -> Result<(), ValidationError> {
    text("title", &s.title)?;
    for (f, v) in [("note", &s.note), ("gap", &s.gap)] {
        if let Some(v) = v {
            text(f, v)?;
        }
    }
    match (&s.file, &s.symbol) {
        (Some(f), Some(sym)) => {
            text("file", f)?;
            text("symbol", sym)?;
            if f.starts_with('/') || f.contains("..") {
                return Err(ValidationError::new("file", "must be a relative path"));
            }
        }
        (None, None) => {
            if s.gap.is_none() {
                return Err(ValidationError::new(
                    "gap",
                    "a step without file and symbol needs a gap",
                ));
            }
        }
        _ => {
            return Err(ValidationError::new(
                "symbol",
                "file and symbol go together",
            ));
        }
    }
    if !s.branches.is_empty() && !allow_branches {
        return Err(ValidationError::new(
            "branches",
            "branches nest only one level",
        ));
    }
    for b in &s.branches {
        text("label", &b.label)?;
        if b.steps.is_empty() {
            return Err(ValidationError::new("steps", "a branch needs steps"));
        }
        for st in &b.steps {
            validate_step(st, false)?;
        }
    }
    Ok(())
}

impl WegDef {
    pub fn validate(&self) -> Result<(), ValidationError> {
        let slug_ok = !self.id.is_empty()
            && self.id.len() <= 40
            && self
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !slug_ok {
            return Err(ValidationError::new("id", "id must be a lowercase slug"));
        }
        text("title", &self.title)?;
        text("summary", &self.summary)?;
        text("graph", &self.graph)?;
        if !WEG_COLORS.contains(&self.color.as_str()) {
            return Err(ValidationError::new(
                "color",
                format!("unknown color {:?}", self.color),
            ));
        }
        if self.steps.is_empty() || self.steps.len() > MAX_WEG_STEPS {
            return Err(ValidationError::new("steps", "need 1 to 30 steps"));
        }
        self.steps.iter().try_for_each(|s| validate_step(s, true))
    }

    /// Alle Schritte samt Abzweigungen in Anzeigereihenfolge.
    pub fn all_steps(&self) -> impl Iterator<Item = &WegStepDef> {
        self.steps
            .iter()
            .flat_map(|s| std::iter::once(s).chain(s.branches.iter().flat_map(|b| b.steps.iter())))
    }
}

/// Aufgelöster Schritt für die Anzeige.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct WegStep {
    pub title: String,
    pub symbol: Option<String>,
    pub file: Option<String>,
    /// Zeile aus dem Code-Graphen, wenn belegt.
    pub line: Option<u32>,
    pub signature: Option<String>,
    /// Erste Doku-Zeile aus dem Code, sonst leer.
    pub doc: Option<String>,
    pub note: Option<String>,
    /// Lücke: aus der Datei oder weil der Graph das Symbol nicht kennt.
    pub gap: Option<String>,
    #[schema(no_recursion)]
    pub branches: Vec<WegBranch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct WegBranch {
    pub label: String,
    pub steps: Vec<WegStep>,
}

/// Kurzform für die Liste.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct WegSummary {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub color: String,
    pub graph: String,
    pub steps: u32,
    pub gaps: u32,
}

/// Ein Weg mit aufgelösten Schritten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Weg {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub color: String,
    pub graph: String,
    /// Commit-Stand des Code-Graphen, auf dem die Zeilen beruhen.
    pub built_at_commit: Option<String>,
    /// `false`, wenn kein Code-Graph mit diesem Namen vorliegt (alle Zeilen fehlen dann).
    pub graph_found: bool,
    pub steps: Vec<WegStep>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(j: &str) -> Result<WegDef, ValidationError> {
        let d: WegDef =
            serde_json::from_str(j).map_err(|e| ValidationError::new("weg", e.to_string()))?;
        d.validate()?;
        Ok(d)
    }

    fn ok() -> String {
        r#"{"id":"a","title":"T","summary":"S","color":"arbeit","graph":"blossom",
        "steps":[{"title":"x","file":"a.rs","symbol":"f"},{"title":"y","gap":"offen"}]}"#
            .into()
    }

    #[test]
    fn parses_valid() {
        assert_eq!(parse(&ok()).unwrap().all_steps().count(), 2);
    }

    #[test]
    fn rejects_step_without_anchor_or_gap() {
        let j = ok().replace(r#""gap":"offen""#, r#""note":"n""#);
        assert!(parse(&j).is_err());
    }

    #[test]
    fn rejects_bad_color_and_path() {
        assert!(parse(&ok().replace("arbeit", "rot")).is_err());
        assert!(parse(&ok().replace("a.rs", "../a.rs")).is_err());
    }
}
