//! Guard: no personal names in shipped texts, docs, tests or code.
//!
//! The repo is public and MCP/API texts are read by other people's models. A hard-coded
//! owner name once made a foreign model file entries under the wrong person. Examples use
//! neutral names (`Alex`, `owner@example.com`); docs say "der Nutzer" or "der Projektinhaber".
//!
//! Allowed: the GitHub account in repo and image addresses (matched as one word with its
//! suffix) and `LICENSE.md` (copyright holder). Everything else fails the test.

use std::fs;
use std::path::{Path, PathBuf};

/// Built from parts so this file does not contain the words it forbids.
fn forbidden() -> Vec<String> {
    [
        ["jak", "ob"],
        ["jan", "nik"],
        ["julian", " rabl"],
        ["julian", "rabl"],
    ]
    .iter()
    .map(|p| p.concat())
    .collect()
}

const SKIP_DIRS: &[&str] = &["target", "node_modules", ".git", "dist", "build", ".gradle"];
const SKIP_FILES: &[&str] = &["LICENSE.md", "no_personal_names.rs"];

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(&p, out);
            }
        } else if !SKIP_FILES.contains(&name.as_str()) {
            out.push(p);
        }
    }
}

/// True when `hay` contains `word` as a whole word (letters and digits delimit).
fn has_word(hay: &str, word: &str) -> bool {
    let b = hay.as_bytes();
    hay.match_indices(word).any(|(i, _)| {
        let before = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        let after = b
            .get(i + word.len())
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        before && after
    })
}

#[test]
fn no_personal_names_in_repo() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    walk(&root, &mut files);
    let words = forbidden();
    let mut hits = Vec::new();
    for f in files {
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        }; // binary files
        for (n, line) in text.lines().enumerate() {
            let low = line.to_lowercase();
            if words.iter().any(|w| has_word(&low, w)) {
                hits.push(format!(
                    "{}:{}",
                    f.strip_prefix(&root).unwrap_or(&f).display(),
                    n + 1
                ));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "personal names found (use neutral examples):\n{}",
        hits.join("\n")
    );
}
