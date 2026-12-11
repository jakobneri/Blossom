//! Obsidian-Vault und Markdown-ZIP (ADR 0022): ZIP lesen, Frontmatter und Tags auswerten.
//!
//! Der Parser kennt weder Datenbank noch Nutzer. Er liefert neutrale Notizen mit stabilem
//! `key` (Pfad im Vault) und `hash`, damit der Service Importe wiederholbar machen kann.
//! `[[Wikilinks]]` bleiben unverändert im Text; Blossom löst sie selbst auf.

use std::io::{Cursor, Read};

use sha2::{Digest, Sha256};

/// Quellart in `import_map`.
pub const SOURCE_KIND: &str = "vault";

/// Obergrenzen gegen ZIP-Bomben und Speicherhunger (Maßstab Pi 5).
pub const MAX_VAULT_NOTES: usize = 50_000;
pub const MAX_NOTE_BYTES: u64 = 1024 * 1024;
pub const MAX_VAULT_TEXT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_TAGS: usize = 64;
const MAX_TAG_LEN: usize = 64;
const MAX_TITLE_LEN: usize = 200;

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("not a valid ZIP file: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("read error: {0}")]
    Io(#[from] std::io::Error),
    #[error("too many notes (max {MAX_VAULT_NOTES})")]
    TooManyNotes,
    #[error("archive contains more than {} MiB of text", MAX_VAULT_TEXT_BYTES / 1024 / 1024)]
    TooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultNote {
    /// Stabile Kennung in der Quelle: Pfad im Vault (ohne Wurzelordner des ZIPs).
    pub key: String,
    /// Relativer Pfad mit `.md`.
    pub path: String,
    pub title: String,
    pub body: String,
    pub tags: Vec<String>,
    /// SHA-256 über Pfad, Titel, Tags und Text (hex).
    pub hash: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultSkipped {
    /// Bilder, PDFs und andere Anhänge (noch nicht importierbar).
    pub attachments: usize,
    /// `.obsidian/`, `.trash/`, versteckte Dateien, macOS-Metadaten.
    pub hidden: usize,
    /// Notizen über 1 MiB oder kein gültiges UTF-8.
    pub unreadable: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedVault {
    pub notes: Vec<VaultNote>,
    pub skipped: VaultSkipped,
}

pub fn parse_vault_zip(bytes: &[u8]) -> Result<ParsedVault, VaultError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut names = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let f = zip.by_index_raw(i)?;
        if !f.is_dir()
            && let Ok(name) = f.name()
        {
            names.push((i, name.replace('\\', "/")));
        }
    }
    let strip = common_root(names.iter().map(|(_, n)| n.as_str()));
    let mut out = ParsedVault::default();
    let mut total = 0u64;
    for (i, name) in names {
        let rel = name.strip_prefix(&strip).unwrap_or(&name).to_owned();
        let segments: Vec<&str> = rel.split('/').collect();
        if segments
            .iter()
            .any(|s| s.starts_with('.') || *s == "__MACOSX" || s.is_empty())
        {
            out.skipped.hidden += 1;
            continue;
        }
        let lower = rel.to_lowercase();
        let is_text =
            lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".txt");
        if !is_text {
            out.skipped.attachments += 1;
            continue;
        }
        let mut file = zip.by_index(i)?;
        if file.size() > MAX_NOTE_BYTES {
            out.skipped.unreadable += 1;
            continue;
        }
        let mut raw = Vec::new();
        file.by_ref()
            .take(MAX_NOTE_BYTES + 1)
            .read_to_end(&mut raw)?;
        total += raw.len() as u64;
        if total > MAX_VAULT_TEXT_BYTES {
            return Err(VaultError::TooLarge);
        }
        let Ok(text) = String::from_utf8(raw) else {
            out.skipped.unreadable += 1;
            continue;
        };
        if text.len() as u64 > MAX_NOTE_BYTES {
            out.skipped.unreadable += 1;
            continue;
        }
        if out.notes.len() >= MAX_VAULT_NOTES {
            return Err(VaultError::TooManyNotes);
        }
        out.notes.push(parse_note(&rel, &text));
    }
    out.notes.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(out)
}

/// Gemeinsamer erster Ordner aller Einträge (Vault-Name), samt `/`. Sonst leer.
fn common_root<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let mut root: Option<&str> = None;
    for n in names {
        let Some((first, _)) = n.split_once('/') else {
            return String::new();
        };
        match root {
            None => root = Some(first),
            Some(r) if r == first => {}
            Some(_) => return String::new(),
        }
    }
    root.map(|r| format!("{r}/")).unwrap_or_default()
}

fn parse_note(rel: &str, text: &str) -> VaultNote {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (front, body) = split_frontmatter(text);
    let mut tags = Vec::new();
    let mut fm_title = None;
    if let Some(front) = front {
        let props = parse_front(front);
        tags.extend(props.tags);
        fm_title = props.title;
    }
    tags.extend(inline_tags(body));
    let tags = clean_tags(tags);

    let stem = rel
        .rsplit('/')
        .next()
        .unwrap_or(rel)
        .rsplit_once('.')
        .map_or(rel, |(s, _)| s);
    let title: String = fm_title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| stem.to_owned())
        .trim()
        .chars()
        .take(MAX_TITLE_LEN)
        .collect();
    let path = match rel.rsplit_once('.') {
        Some((base, _)) => format!("{base}.md"),
        None => format!("{rel}.md"),
    };
    let body = body.trim_start_matches(['\r', '\n']).to_owned();

    let mut h = Sha256::new();
    for part in [
        path.as_str(),
        title.as_str(),
        &tags.join("\u{1f}"),
        body.as_str(),
    ] {
        h.update(part.as_bytes());
        h.update([0]);
    }
    let hash = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    VaultNote {
        key: rel.to_owned(),
        path,
        title,
        body,
        tags,
        hash,
    }
}

fn split_frontmatter(text: &str) -> (Option<&str>, &str) {
    let rest = match text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    {
        Some(r) => r,
        None => return (None, text),
    };
    let mut pos = 0;
    for line in rest.split_inclusive('\n') {
        let t = line.trim_end();
        if t == "---" || t == "..." {
            return (Some(&rest[..pos]), &rest[pos + line.len()..]);
        }
        pos += line.len();
    }
    (None, text)
}

#[derive(Default)]
struct Front {
    tags: Vec<String>,
    title: Option<String>,
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let s = s
        .strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
        .unwrap_or(s);
    s.trim().to_owned()
}

/// Nur `tags`/`tag` und `title`; alles andere bleibt unberührt (und wird verworfen).
fn parse_front(front: &str) -> Front {
    let mut out = Front::default();
    let mut in_tags = false;
    for line in front.lines() {
        let trimmed = line.trim();
        if in_tags {
            if let Some(item) = trimmed.strip_prefix("- ") {
                out.tags.push(unquote(item));
                continue;
            }
            if trimmed.is_empty() {
                continue;
            }
            in_tags = false;
        }
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_lowercase().as_str() {
            "title" if !value.is_empty() => out.title = Some(unquote(value)),
            "tags" | "tag" => {
                if value.is_empty() {
                    in_tags = true;
                } else {
                    let v = value.trim_start_matches('[').trim_end_matches(']');
                    // Obsidian erlaubt Komma- oder Leerzeichen-getrennt.
                    let sep = if v.contains(',') { ',' } else { ' ' };
                    out.tags.extend(v.split(sep).map(unquote));
                }
            }
            _ => {}
        }
    }
    out
}

/// `#tag` im Text, außerhalb von Codeblöcken und Inline-Code.
fn inline_tags(body: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut fence = false;
    for line in body.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let mut in_code = false;
        let mut prev: Option<char> = None;
        for (i, c) in line.char_indices() {
            if c == '`' {
                in_code = !in_code;
            } else if c == '#' && !in_code && prev.is_none_or(|p| p.is_whitespace() || p == '(') {
                let tag: String = line[i + 1..]
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
                    .collect();
                let tag = tag.trim_end_matches('/');
                if tag.chars().any(|c| !c.is_ascii_digit()) && !tag.starts_with('/') {
                    tags.push(tag.to_owned());
                }
            }
            prev = Some(c);
        }
    }
    tags
}

fn clean_tags(raw: Vec<String>) -> Vec<String> {
    let mut tags: Vec<String> = raw
        .into_iter()
        .map(|t| t.trim().trim_start_matches('#').trim().to_lowercase())
        .filter(|t| !t.is_empty() && t.chars().count() <= MAX_TAG_LEN)
        .filter(|t| !t.chars().any(char::is_control))
        .collect();
    tags.sort();
    tags.dedup();
    tags.truncate(MAX_TAGS);
    tags
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in files {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn parses_vault_with_root_folder_frontmatter_and_tags() {
        let zip = zip_of(&[
            (
                "Vault/Projekte/Idee.md",
                b"---\ntags: [Rust, pi5]\ntitle: Gro\xC3\x9Fe Idee\nfoo: bar\n---\n# Kopf\nText #inline und [[Andere]]\n```\n#nichts\n```\n",
            ),
            ("Vault/Andere.md", b"---\ntags:\n  - a\n  - \"b\"\n---\nhi"),
            ("Vault/.obsidian/app.json", b"{}"),
            ("Vault/bild.png", b"\x89PNG"),
            ("Vault/Journal/2026.txt", b"plain"),
        ]);
        let v = parse_vault_zip(&zip).unwrap();
        assert_eq!(v.skipped.attachments, 1);
        assert_eq!(v.skipped.hidden, 1);
        let paths: Vec<_> = v.notes.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(paths, ["Andere.md", "Journal/2026.md", "Projekte/Idee.md"]);
        let idee = &v.notes[2];
        assert_eq!(idee.title, "Große Idee");
        assert_eq!(idee.tags, ["inline", "pi5", "rust"]);
        assert!(idee.body.starts_with("# Kopf"));
        assert!(idee.body.contains("[[Andere]]"));
        assert_eq!(v.notes[0].tags, ["a", "b"]);
        assert_eq!(v.notes[1].title, "2026");
    }

    #[test]
    fn hash_is_stable_and_changes_with_content() {
        let a = parse_note("x.md", "hallo");
        let b = parse_note("x.md", "hallo");
        let c = parse_note("x.md", "hallo!");
        assert_eq!(a.hash, b.hash);
        assert_ne!(a.hash, c.hash);
    }

    #[test]
    fn headings_and_urls_are_not_tags() {
        let n = parse_note(
            "x.md",
            "# Titel\nsiehe http://a.de/#frag und #123 und #ok\n",
        );
        assert_eq!(n.tags, ["ok"]);
    }

    #[test]
    fn zip_without_root_folder_keeps_paths() {
        let zip = zip_of(&[("a.md", b"x"), ("Ordner/b.md", b"y")]);
        let v = parse_vault_zip(&zip).unwrap();
        assert_eq!(v.notes[0].path, "Ordner/b.md");
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(parse_vault_zip(b"nope").is_err());
    }
}
