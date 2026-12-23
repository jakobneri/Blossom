//! Prüfung der Wege gegen den Code (ADR 0027): jede Datei existiert, jedes Symbol kommt vor.
//! Läuft mit `cargo test --workspace`, also vor jedem Release lokal.

use std::path::Path;

use blossom_service::wege_definitions;

fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + word.len()..].chars().next();
        let boundary = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        boundary(before) && boundary(after)
    })
}

#[test]
fn wege_match_the_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let defs = wege_definitions();
    assert!(!defs.is_empty(), "no valid weg files");
    let mut problems = Vec::new();
    for def in defs {
        for step in def.all_steps() {
            let (Some(file), Some(symbol)) = (&step.file, &step.symbol) else {
                continue;
            };
            match std::fs::read_to_string(root.join(file)) {
                Err(_) => problems.push(format!("{}: file missing: {file}", def.id)),
                Ok(text) if !has_word(&text, symbol) => {
                    problems.push(format!("{}: {symbol} not found in {file}", def.id));
                }
                Ok(_) => {}
            }
        }
    }
    assert!(
        problems.is_empty(),
        "wege drifted from code:\n{}",
        problems.join("\n")
    );
}

#[test]
fn all_embedded_files_parse() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("wege");
    let files = std::fs::read_dir(dir).unwrap().count();
    assert_eq!(
        files,
        wege_definitions().len(),
        "a weg file is invalid or not embedded"
    );
}
