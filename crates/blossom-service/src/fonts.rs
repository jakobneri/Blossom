//! Eigene Schriften (S1b). Nur Nutzer, nie Agenten. Der Inhalt wird am Kopf und am
//! Tabellenverzeichnis geprüft, nie dekomprimiert; gespeichert wird unter der ID.

use blossom_domain::{Actor, Id, Scope, ValidationError};
use serde::Serialize;

use crate::{Error, Result, Service, server_config::is_user};

/// Größte Schriftdatei.
pub const MAX_FONT_BYTES: usize = 1024 * 1024;
/// Schriften je Nutzer und Gesamtgröße je Instanz.
const MAX_FONTS_PER_USER: i64 = 20;
const MAX_FONT_BYTES_TOTAL: i64 = 20 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 40;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Font {
    pub id: Id,
    pub name: String,
    /// `woff2`, `woff`, `ttf` oder `otf`.
    pub format: String,
    pub size: i64,
    pub created_at: i64,
    /// Pfad der Datei, mit Anmeldung abrufbar.
    pub url: String,
    /// Wert für `ui.fonts.*`.
    pub value: String,
}

impl From<blossom_store::FontRow> for Font {
    fn from(r: blossom_store::FontRow) -> Self {
        Self {
            url: format!("/api/v1/fonts/{}/file", r.id),
            value: format!("upload:{}", r.id),
            id: r.id,
            name: r.name,
            format: r.format,
            size: r.size,
            created_at: r.created_at,
        }
    }
}

/// Eine Schriftdatei zum Ausliefern.
#[derive(Debug)]
pub struct FontFile {
    pub format: &'static str,
    pub data: Vec<u8>,
}

/// `Content-Type` für ein Format.
pub fn font_mime(format: &str) -> &'static str {
    match format {
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "font/otf",
    }
}

fn be16(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from(u16::from_be_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn be32(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from(u32::from_be_bytes(
        b.get(at..at + 4)?.try_into().ok()?,
    )))
}

/// Erkennt die Art einer Schrift am Inhalt. Es wird nur gelesen, nie dekomprimiert.
pub(crate) fn sniff(b: &[u8]) -> Option<&'static str> {
    let len = b.len() as u64;
    let magic = b.get(..4)?;
    match magic {
        // WOFF2: 48 Byte Kopf, `length` muss die Dateigröße sein.
        b"wOF2" => (b.len() >= 48 && be32(b, 8)? == len && be16(b, 12)? > 0 && be32(b, 20)? > 0)
            .then_some("woff2"),
        // WOFF: 44 Byte Kopf, Tabellenverzeichnis (20 Byte je Tabelle) liegt in der Datei.
        b"wOFF" => {
            let tables = be16(b, 12)?;
            (b.len() >= 44
                && be32(b, 8)? == len
                && tables > 0
                && be16(b, 14)? == 0
                && 44 + tables * 20 <= len
                && (0..tables).all(|i| {
                    let at = 44 + (i * 20) as usize;
                    match (be32(b, at + 4), be32(b, at + 8)) {
                        (Some(off), Some(clen)) => off + clen <= len,
                        _ => false,
                    }
                }))
            .then_some("woff")
        }
        // sfnt (TrueType oder OpenType/CFF): Tabellenverzeichnis ab Byte 12, 16 Byte je Tabelle.
        [0, 1, 0, 0] | b"true" | b"OTTO" => {
            let tables = be16(b, 4)?;
            let ok = tables > 0
                && tables <= 256
                && 12 + tables * 16 <= len
                && (0..tables).all(|i| {
                    let at = 12 + (i * 16) as usize;
                    match (be32(b, at + 8), be32(b, at + 12)) {
                        (Some(off), Some(tlen)) => off + tlen <= len,
                        _ => false,
                    }
                });
            ok.then_some(if magic == b"OTTO" { "otf" } else { "ttf" })
        }
        _ => None,
    }
}

fn invalid(msg: impl Into<String>) -> Error {
    Error::Validation(ValidationError::new("name", msg))
}

/// Prüft einen vom Nutzer gegebenen Namen: 1 bis 40 Zeichen aus Buchstaben, Ziffern,
/// Leerzeichen, `-`, `_` und `.`, das erste Zeichen ein Buchstabe oder eine Ziffer.
/// Kombinierende Zeichen sind keine Buchstaben und damit nicht erlaubt, so gibt es keine
/// zwei Schreibweisen desselben Namens.
fn check_name(name: &str) -> Result<()> {
    let n = name.chars().count();
    if n == 0 || n > MAX_NAME_CHARS {
        return Err(invalid("must be 1 to 40 characters"));
    }
    if !name.chars().next().is_some_and(char::is_alphanumeric) {
        return Err(invalid("must start with a letter or digit"));
    }
    if !name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
    {
        return Err(invalid("may only contain letters, digits, spaces, - _ ."));
    }
    Ok(())
}

/// Name aus dem Dateinamen: ohne Endung und Pfad, Ungültiges wird zu `-`.
fn name_from_filename(filename: &str) -> String {
    let base = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_start_matches(|c: char| !c.is_alphanumeric());
    let name: String = trimmed.chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end().to_owned();
    if name.is_empty() {
        "font".to_owned()
    } else {
        name
    }
}

fn require_user(actor: &Actor) -> Result<()> {
    if is_user(actor) {
        Ok(())
    } else {
        Err(Error::Forbidden(Scope::Admin))
    }
}

impl Service {
    pub fn list_fonts(&self, actor: &Actor) -> Result<Vec<Font>> {
        require_user(actor)?;
        let rows = self.store.read(|repo| repo.list_fonts(actor.owner_id))?;
        Ok(rows.into_iter().map(Font::from).collect())
    }

    /// Nimmt eine Schrift an. `data` ist schon auf [`MAX_FONT_BYTES`] begrenzt (der Aufrufer
    /// bricht den Datenstrom ab); hier wird es noch einmal geprüft.
    pub fn upload_font(
        &self,
        actor: &Actor,
        name: Option<&str>,
        filename: Option<&str>,
        data: &[u8],
    ) -> Result<Font> {
        require_user(actor)?;
        // Verknüpfte Konten haben hier keinen persönlichen Bereich (ADR 0030).
        if self.needs_workspace(actor)? {
            return Err(Error::NotFound);
        }
        if data.len() > MAX_FONT_BYTES {
            return Err(Error::TooLarge {
                max_bytes: MAX_FONT_BYTES as u64,
            });
        }
        let format = sniff(data).ok_or(Error::UnsupportedType)?;
        let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => {
                check_name(n)?;
                n.to_owned()
            }
            None => name_from_filename(filename.unwrap_or("")),
        };
        let key = name.to_lowercase();
        let id = Id::new();
        let now = blossom_domain::now();
        self.store.write(|repo| {
            let (count, total) = repo.font_usage(actor.owner_id)?;
            if count >= MAX_FONTS_PER_USER {
                return Err(Error::Validation(ValidationError::new(
                    "file",
                    "at most 20 fonts per user",
                )));
            }
            if total + data.len() as i64 > MAX_FONT_BYTES_TOTAL {
                return Err(Error::Validation(ValidationError::new(
                    "file",
                    "font storage of this instance is full",
                )));
            }
            if repo.font_name_taken(actor.owner_id, &key)? {
                return Err(Error::conflict("a font with this name exists", None));
            }
            repo.insert_font(id, actor.owner_id, &name, &key, format, data, now)?;
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "font.upload",
                &format!("font:{id}"),
                now,
            )?;
            Ok::<_, Error>(())
        })?;
        Ok(Font::from(blossom_store::FontRow {
            id,
            name,
            format: format.to_owned(),
            size: data.len() as i64,
            created_at: now,
        }))
    }

    pub fn delete_font(&self, actor: &Actor, id: Id) -> Result<()> {
        require_user(actor)?;
        let now = blossom_domain::now();
        self.store.write(|repo| {
            if !repo.delete_font(actor.owner_id, id)? {
                return Err(Error::NotFound);
            }
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "font.delete",
                &format!("font:{id}"),
                now,
            )?;
            Ok::<_, Error>(())
        })
    }

    pub fn font_file(&self, actor: &Actor, id: Id) -> Result<FontFile> {
        require_user(actor)?;
        let (row, data) = self
            .store
            .read(|repo| repo.font_with_data(actor.owner_id, id))?
            .ok_or(Error::NotFound)?;
        let format = match row.format.as_str() {
            "woff2" => "woff2",
            "woff" => "woff",
            "ttf" => "ttf",
            _ => "otf",
        };
        Ok(FontFile { format, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sfnt(magic: &[u8; 4]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(magic);
        b.extend_from_slice(&1u16.to_be_bytes()); // numTables
        b.extend_from_slice(&[0; 6]);
        // Eintrag: Tag, Prüfsumme, Offset 28, Länge 4
        b.extend_from_slice(b"head");
        b.extend_from_slice(&[0; 4]);
        b.extend_from_slice(&28u32.to_be_bytes());
        b.extend_from_slice(&4u32.to_be_bytes());
        b.extend_from_slice(&[0; 4]);
        b
    }

    #[test]
    fn sniffs_by_content_not_by_name() {
        assert_eq!(sniff(&sfnt(&[0, 1, 0, 0])), Some("ttf"));
        assert_eq!(sniff(&sfnt(b"OTTO")), Some("otf"));
        let mut cut = sfnt(&[0, 1, 0, 0]);
        cut.truncate(20); // Tabelle ragt über das Ende
        assert_eq!(sniff(&cut), None);
        for bad in [
            &b"<svg onload=alert(1)>"[..],
            b"%PDF-1.7",
            b"GIF89a....",
            b"",
            b"ttcf\0\0\0\0\0\0\0\0\0\0\0\0",
        ] {
            assert_eq!(sniff(bad), None);
        }
        // Falsche Längenangabe im WOFF2-Kopf.
        let mut w2 = vec![0u8; 64];
        w2[..4].copy_from_slice(b"wOF2");
        w2[8..12].copy_from_slice(&999u32.to_be_bytes());
        assert_eq!(sniff(&w2), None);
        w2[8..12].copy_from_slice(&64u32.to_be_bytes());
        w2[12..14].copy_from_slice(&1u16.to_be_bytes());
        w2[20..24].copy_from_slice(&10u32.to_be_bytes());
        assert_eq!(sniff(&w2), Some("woff2"));
    }

    #[test]
    fn names_follow_the_contract() {
        for ok in ["Fraunces", "My Font 2", "a.b-c_d", "Überschrift"] {
            assert!(check_name(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            ".hidden",
            "..",
            " lead",
            "a/b",
            "a\\b",
            "x<y",
            "e\u{301}",
            &"a".repeat(41),
        ] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
        assert_eq!(name_from_filename("C:\\fonts\\My Font.woff2"), "My Font");
        assert_eq!(name_from_filename("../../etc/passwd"), "passwd");
        assert_eq!(name_from_filename("...woff2"), "font");
        assert_eq!(name_from_filename("a<b>.ttf"), "a-b-");
    }
}
