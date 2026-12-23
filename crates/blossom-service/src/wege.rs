//! Wege: Abläufe im Code (ADR 0027). Definitionen sind ins Binary eingebettet,
//! Zeile, Signatur und Doku kommen aus dem Code-Graphen des Nutzers.

use std::sync::OnceLock;

use blossom_domain::{
    Actor, CodeNode, Scope, Weg, WegBranch, WegDef, WegStep, WegStepDef, WegSummary,
};

use crate::{Error, Result, Service, require};

const FILES: [&str; 8] = [
    include_str!("../wege/speichern.json"),
    include_str!("../wege/suchen.json"),
    include_str!("../wege/anmelden.json"),
    include_str!("../wege/einsortieren.json"),
    include_str!("../wege/loeschen.json"),
    include_str!("../wege/agent-wissen.json"),
    include_str!("../wege/einbetten.json"),
    include_str!("../wege/sicherung.json"),
];

/// Liest und prüft eine Weg-Datei (JSON).
fn parse(json: &str) -> std::result::Result<WegDef, String> {
    let def: WegDef = serde_json::from_str(json).map_err(|e| e.to_string())?;
    def.validate().map_err(|e| e.to_string())?;
    Ok(def)
}

/// Eingebettete Definitionen (beim ersten Zugriff geparst; Fehler fängt der Test ab).
pub fn definitions() -> &'static [WegDef] {
    static DEFS: OnceLock<Vec<WegDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        FILES
            .iter()
            .filter_map(|j| match parse(j) {
                Ok(d) => Some(d),
                Err(e) => {
                    tracing::error!(error = %e, "invalid weg file skipped");
                    None
                }
            })
            .collect()
    })
}

/// Normalisiert ein Graph-Label (`.save()`, `Foo.save()`) auf den letzten Namen.
fn norm(label: &str) -> &str {
    let l = label.trim().trim_end_matches("()");
    l.rsplit(['.', ':']).next().unwrap_or(l).trim()
}

fn first_line(loc: &str) -> Option<u32> {
    let digits: String = loc
        .trim_start_matches('L')
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn find<'a>(nodes: &'a [CodeNode], file: &str, symbol: &str) -> Option<&'a CodeNode> {
    let want = norm(symbol);
    nodes.iter().find(|n| {
        norm(&n.label) == want
            && n.source_file
                .as_deref()
                .is_some_and(|f| f == file || f.ends_with(&format!("/{file}")))
    })
}

fn resolve_step(def: &WegStepDef, nodes: Option<&[CodeNode]>) -> WegStep {
    let node = match (nodes, &def.file, &def.symbol) {
        (Some(ns), Some(f), Some(s)) => find(ns, f, s),
        _ => None,
    };
    let gap = def.gap.clone().or_else(|| {
        (def.symbol.is_some() && node.is_none()).then(|| "Im Code-Graphen nicht belegt.".to_owned())
    });
    WegStep {
        title: def.title.clone(),
        symbol: def.symbol.clone(),
        file: def.file.clone(),
        line: node
            .and_then(|n| n.source_location.as_deref())
            .and_then(first_line),
        signature: node.and_then(|n| n.signature.clone()),
        doc: node.and_then(|n| n.doc.clone()),
        note: def.note.clone(),
        gap,
        branches: def
            .branches
            .iter()
            .map(|b| WegBranch {
                label: b.label.clone(),
                steps: b.steps.iter().map(|s| resolve_step(s, nodes)).collect(),
            })
            .collect(),
    }
}

impl Service {
    /// Alle Wege in fester Reihenfolge. Lücken zählen nur die in der Datei genannten.
    pub fn list_wege(&self, actor: &Actor) -> Result<Vec<WegSummary>> {
        require(actor, Scope::NotesRead)?;
        Ok(definitions()
            .iter()
            .map(|d| WegSummary {
                id: d.id.clone(),
                title: d.title.clone(),
                summary: d.summary.clone(),
                color: d.color.clone(),
                graph: d.graph.clone(),
                steps: u32::try_from(d.all_steps().count()).unwrap_or(u32::MAX),
                gaps: u32::try_from(d.all_steps().filter(|s| s.gap.is_some()).count())
                    .unwrap_or(u32::MAX),
            })
            .collect())
    }

    /// Ein Weg mit Zeilen, Signaturen und Doku aus dem Code-Graphen.
    pub fn get_weg(&self, actor: &Actor, id: &str) -> Result<Weg> {
        require(actor, Scope::NotesRead)?;
        let def = definitions()
            .iter()
            .find(|d| d.id == id)
            .ok_or(Error::NotFound)?;
        let loaded = self.store.read(|repo| {
            let graph = repo
                .list_code_graphs(actor.owner_id)?
                .into_iter()
                .find(|g| g.name.eq_ignore_ascii_case(&def.graph));
            match graph {
                Some(g) => {
                    let nodes = repo.load_code_nodes(actor.owner_id, g.id)?;
                    Ok::<_, Error>(Some((g.built_at_commit, nodes)))
                }
                None => Ok(None),
            }
        })?;
        let (commit, nodes) = match loaded {
            Some((c, n)) => (c, Some(n)),
            None => (None, None),
        };
        Ok(Weg {
            id: def.id.clone(),
            title: def.title.clone(),
            summary: def.summary.clone(),
            color: def.color.clone(),
            graph: def.graph.clone(),
            built_at_commit: commit,
            graph_found: nodes.is_some(),
            steps: def
                .steps
                .iter()
                .map(|s| resolve_step(s, nodes.as_deref()))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_lines() {
        assert_eq!(norm(".save_entry()"), "save_entry");
        assert_eq!(norm("NeuApi.save()"), "save");
        assert_eq!(first_line("L1-L20"), Some(1));
        assert_eq!(first_line("L364"), Some(364));
    }
}
