//! Virtuelle Ordner (Spec §7): Notizen tragen einen Pfad wie `Projekte/Blossom/Idee.md`,
//! Ordner ergeben sich aus den Pfaden. Pfade sind relativ, ohne führenden Slash.

use std::fmt;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::ValidationError;

const MAX_PATH_LEN: usize = 512;
const MAX_SEGMENT_LEN: usize = 255;
const MAX_DEPTH: usize = 32;
const MAX_SLUG_LEN: usize = 120;
pub const INBOX: &str = "Inbox";

fn check_segments(field: &'static str, path: &str) -> Result<(), ValidationError> {
    if path.len() > MAX_PATH_LEN {
        return Err(ValidationError::new(field, "too long"));
    }
    let mut depth = 0;
    for seg in path.split('/') {
        depth += 1;
        if seg.is_empty() {
            return Err(ValidationError::new(field, "empty path segment"));
        }
        if seg == "." || seg == ".." {
            return Err(ValidationError::new(field, "'.' and '..' are not allowed"));
        }
        if seg.len() > MAX_SEGMENT_LEN {
            return Err(ValidationError::new(field, "path segment too long"));
        }
        if seg.trim() != seg {
            return Err(ValidationError::new(
                field,
                "path segments must not start or end with whitespace",
            ));
        }
        if seg.chars().any(|c| c.is_control() || c == '\\') {
            return Err(ValidationError::new(
                field,
                "control characters and backslashes are not allowed",
            ));
        }
    }
    if depth > MAX_DEPTH {
        return Err(ValidationError::new(field, "too deeply nested"));
    }
    Ok(())
}

/// Ordnerpfad ohne Slash am Anfang und Ende. Die Wurzel ist der leere Pfad.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, example = "Projekte/Blossom")]
pub struct FolderPath(String);

impl FolderPath {
    pub fn root() -> Self {
        Self(String::new())
    }

    pub fn inbox() -> Self {
        Self(INBOX.into())
    }

    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        let trimmed = raw.trim().trim_matches('/');
        if trimmed.is_empty() {
            return Ok(Self::root());
        }
        check_segments("path", trimmed)?;
        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// Präfix für Abfragen nach Inhalten dieses Ordners (`""` oder `"a/b/"`).
    pub fn prefix(&self) -> String {
        if self.is_root() {
            String::new()
        } else {
            format!("{}/", self.0)
        }
    }

    pub fn join(&self, name: &str) -> Result<NotePath, ValidationError> {
        NotePath::parse(&format!("{}{name}", self.prefix()))
    }

    pub fn parent(&self) -> Option<FolderPath> {
        if self.is_root() {
            return None;
        }
        Some(match self.0.rsplit_once('/') {
            Some((parent, _)) => Self(parent.to_owned()),
            None => Self::root(),
        })
    }
}

impl fmt::Display for FolderPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for FolderPath {
    type Error = ValidationError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse(&s)
    }
}

impl From<FolderPath> for String {
    fn from(p: FolderPath) -> Self {
        p.0
    }
}

/// Vollständiger Notizpfad inkl. Dateiname, z. B. `Projekte/Blossom/Idee.md`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, example = "Projekte/Blossom/Idee.md")]
pub struct NotePath(String);

impl NotePath {
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        let trimmed = raw.trim().trim_start_matches('/');
        if trimmed.is_empty() {
            return Err(ValidationError::new("path", "must not be empty"));
        }
        if trimmed.ends_with('/') {
            return Err(ValidationError::new(
                "path",
                "must name a file, not a folder",
            ));
        }
        check_segments("path", trimmed)?;
        Ok(Self(trimmed.to_owned()))
    }

    /// Pfad für eine neue Notiz: ohne Angabe in `Inbox/`, endet die Angabe auf `/`,
    /// ist sie ein Ordner; der Dateiname kommt dann aus dem Titel.
    pub fn resolve(raw: Option<&str>, title: &str) -> Result<Self, ValidationError> {
        let file = format!("{}.md", slugify(title));
        match raw.map(str::trim) {
            None | Some("") => FolderPath::inbox().join(&file),
            Some(p) if p.ends_with('/') => FolderPath::parse(p)?.join(&file),
            Some(p) => Self::parse(p),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn folder(&self) -> FolderPath {
        match self.0.rsplit_once('/') {
            Some((folder, _)) => FolderPath(folder.to_owned()),
            None => FolderPath::root(),
        }
    }

    pub fn file_name(&self) -> &str {
        self.0.rsplit_once('/').map_or(&self.0, |(_, f)| f)
    }

    /// Variante bei Namenskollision: `Idee.md` → `Idee (2).md`.
    pub fn with_suffix(&self, n: u32) -> Self {
        let (stem, ext) = match self.0.rsplit_once('.') {
            Some((stem, ext)) if !stem.ends_with('/') && !stem.is_empty() => {
                (stem, format!(".{ext}"))
            }
            _ => (self.0.as_str(), String::new()),
        };
        Self(format!("{stem} ({n}){ext}"))
    }
}

impl fmt::Display for NotePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for NotePath {
    type Error = ValidationError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse(&s)
    }
}

impl From<NotePath> for String {
    fn from(p: NotePath) -> Self {
        p.0
    }
}

/// Dateiname aus einem Titel: Unicode bleibt, nur problematische Zeichen werden ersetzt.
pub fn slugify(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for c in title.trim().chars() {
        let c = match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '#' | '[' | ']' => '-',
            c if c.is_control() => ' ',
            c => c,
        };
        if c == ' ' && out.ends_with(' ') {
            continue;
        }
        out.push(c);
    }
    let mut slug: String = out
        .trim_matches(|c: char| c == ' ' || c == '.' || c == '-')
        .chars()
        .take(MAX_SLUG_LEN)
        .collect();
    slug.truncate(slug.trim_end().len());
    if slug.is_empty() {
        "Unbenannt".into()
    } else {
        slug
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_new_note_paths() {
        assert_eq!(
            NotePath::resolve(None, "Idee: Blossom?").unwrap().as_str(),
            "Inbox/Idee- Blossom.md"
        );
        assert_eq!(
            NotePath::resolve(Some("/Projekte/Blossom/"), "Idee")
                .unwrap()
                .as_str(),
            "Projekte/Blossom/Idee.md"
        );
        assert_eq!(
            NotePath::resolve(Some("Projekte/X.md"), "egal")
                .unwrap()
                .as_str(),
            "Projekte/X.md"
        );
    }

    #[test]
    fn rejects_bad_paths() {
        for bad in [
            "", "a//b.md", "../x.md", "a/./b.md", "a\\b.md", " a/b.md/", "a /b",
        ] {
            assert!(NotePath::parse(bad).is_err(), "{bad:?}");
        }
        assert!(FolderPath::parse("a/../b").is_err());
    }

    #[test]
    fn folder_helpers() {
        let p = NotePath::parse("A/B/c.md").unwrap();
        assert_eq!(p.folder().as_str(), "A/B");
        assert_eq!(p.file_name(), "c.md");
        assert_eq!(p.folder().parent().unwrap().as_str(), "A");
        assert!(FolderPath::parse("/").unwrap().is_root());
        assert_eq!(FolderPath::parse("A/").unwrap().prefix(), "A/");
        assert_eq!(
            NotePath::parse("x.md").unwrap().folder(),
            FolderPath::root()
        );
    }

    #[test]
    fn suffix_on_collision() {
        let p = NotePath::parse("A/Idee.md").unwrap();
        assert_eq!(p.with_suffix(2).as_str(), "A/Idee (2).md");
        assert_eq!(
            NotePath::parse("A/README").unwrap().with_suffix(3).as_str(),
            "A/README (3)"
        );
    }

    #[test]
    fn slug_fallback() {
        assert_eq!(slugify("  ...  "), "Unbenannt");
        assert_eq!(slugify("Über  Kirschblüten"), "Über Kirschblüten");
    }
}
