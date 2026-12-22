//! Feste Regeln: „alles mit ‚Zelt‘ immer in dieses Thema“ (ADR 0026, Punkt 4). Nur der
//! Nutzer legt sie an. Eine Regel gilt sofort für alle Einträge, die weder Nutzer noch
//! Agent zugeordnet haben.

use blossom_domain::{Actor, Id, Scope, Source, Timestamp, ValidationError, now};
use blossom_store::{Repo, RuleRow};
use serde::{Deserialize, Serialize};

use crate::{
    Error, Result, Service,
    entries::TopicRef,
    error::check_version,
    require,
    topics::{self, Resolved, Target},
};

const MAX_WORDS: usize = 20;
const MAX_WORD_CHARS: usize = 60;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Rule {
    pub id: Id,
    pub words: Vec<String>,
    pub field: String,
    pub topic: Option<TopicRef>,
    pub created_at: Timestamp,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRule {
    /// Eines der Wörter genügt.
    pub words: Vec<String>,
    pub target: Target,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RulePatch {
    pub version: Option<i64>,
    pub words: Option<Vec<String>>,
    pub target: Option<Target>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct SavedRule {
    pub rule: Rule,
    /// So viele Einträge hat die Regel sofort einsortiert.
    pub assigned: usize,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RuleList {
    pub items: Vec<Rule>,
    pub total: usize,
    pub next_cursor: Option<String>,
}

fn invalid(field: &'static str, msg: impl Into<String>) -> Error {
    Error::Validation(ValidationError::new(field, msg))
}

fn clean_words(words: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for w in words {
        let w = w.split_whitespace().collect::<Vec<_>>().join(" ");
        if w.is_empty() || w.chars().count() > MAX_WORD_CHARS || w.chars().any(char::is_control) {
            return Err(invalid(
                "words",
                format!("each word 1 to {MAX_WORD_CHARS} characters"),
            ));
        }
        if !out.iter().any(|o| o.to_lowercase() == w.to_lowercase()) {
            out.push(w);
        }
    }
    if out.is_empty() || out.len() > MAX_WORDS {
        return Err(invalid("words", format!("1 to {MAX_WORDS} words")));
    }
    Ok(out)
}

/// Kleingeschriebene Wörter eines Texts.
pub(crate) fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Kommt das Wort (oder die Wortfolge) im Token-Strom vor, als ganze Wörter?
fn contains_word(tokens: &[String], word: &str) -> bool {
    let w = tokens_of_word(word);
    !w.is_empty() && tokens.windows(w.len()).any(|win| win == w.as_slice())
}

fn tokens_of_word(word: &str) -> Vec<String> {
    tokens(word)
}

/// Aktive Regel eines Eintrags: das längste passende Wort gewinnt, dann die ältere Regel.
pub(crate) fn best_rule<'a>(
    rules: &'a [(RuleRow, Vec<String>)],
    title: &str,
    text: &str,
) -> Option<&'a RuleRow> {
    let toks = tokens(&format!("{title}\n{text}"));
    rules
        .iter()
        .filter_map(|(r, words)| {
            let best = words
                .iter()
                .filter(|w| contains_word(&toks, w))
                .map(|w| w.chars().count())
                .max()?;
            Some((best, r))
        })
        .max_by(|a, b| {
            a.0.cmp(&b.0)
                .then(b.1.created_at.cmp(&a.1.created_at))
                .then(b.1.id.cmp(&a.1.id))
        })
        .map(|(_, r)| r)
}

pub(crate) fn parsed(rows: Vec<RuleRow>) -> Vec<(RuleRow, Vec<String>)> {
    rows.into_iter()
        .map(|r| {
            let words = serde_json::from_str(&r.words).unwrap_or_default();
            (r, words)
        })
        .collect()
}

/// Ordnet alle freien Einträge nach den Regeln zu. Liefert, wie viele Einträge zu
/// `for_rule` gekommen sind.
pub(crate) fn apply(repo: &Repo<'_>, actor: &Actor, for_rule: Option<Id>) -> Result<usize> {
    let ws = actor.workspace_id();
    let rules = parsed(repo.list_rules(ws)?);
    if rules.is_empty() {
        return Ok(0);
    }
    let ts = now();
    let mut assigned = 0;
    for e in repo.rule_candidates(ws)? {
        let Some(r) = best_rule(&rules, &e.title, &e.text) else {
            continue;
        };
        let target = (
            r.topic_id,
            r.topic_id.is_none().then_some(r.field_id.as_str()),
        );
        let current = repo.placement_of(&e.kind, e.id)?;
        let same = current
            .as_ref()
            .is_some_and(|(t, f, o)| *t == target.0 && f.as_deref() == target.1 && o == "rule");
        if same {
            continue;
        }
        repo.set_placement(ws, &e.kind, e.id, target, "rule", None, ts)?;
        if Some(r.id) == for_rule {
            assigned += 1;
        }
    }
    Ok(assigned)
}

fn user_only(actor: &Actor) -> Result<()> {
    if actor.source == Source::Agent {
        return Err(Error::UserOnly);
    }
    require(actor, Scope::NotesWrite)
}

fn view(repo: &Repo<'_>, ws: Id, row: &RuleRow) -> Result<Rule> {
    let topic = match row.topic_id {
        Some(id) => repo
            .get_entity(ws, id)?
            .map(|e| TopicRef { id, name: e.name }),
        None => None,
    };
    Ok(Rule {
        id: row.id,
        words: serde_json::from_str(&row.words).unwrap_or_default(),
        field: row.field_id.clone(),
        topic,
        created_at: row.created_at,
        version: row.version,
    })
}

impl Service {
    pub fn list_rules(&self, actor: &Actor) -> Result<RuleList> {
        require(actor, Scope::NotesRead)?;
        let ws = actor.workspace_id();
        let known = self.known_fields(actor)?;
        self.store.read(|repo| {
            let items: Vec<Rule> = repo
                .list_rules(ws)?
                .iter()
                .filter(|r| crate::visibility::field_visible(actor, &known, &r.field_id))
                .map(|r| view(repo, ws, r))
                .collect::<Result<_>>()?;
            Ok(RuleList {
                total: items.len(),
                items,
                next_cursor: None,
            })
        })
    }

    pub fn create_rule(&self, actor: &Actor, input: NewRule) -> Result<SavedRule> {
        user_only(actor)?;
        let words = clean_words(&input.words)?;
        let known = self.known_fields(actor)?;
        let ws = actor.workspace_id();
        self.notify(self.store.write(|repo| {
            let Resolved { field, topic } = topics::resolve(repo, actor, &input.target, &known)?;
            let ts = now();
            let row = RuleRow {
                id: Id::new(),
                words: serde_json::to_string(&words).map_err(Error::internal)?,
                field_id: field,
                topic_id: topic,
                created_at: ts,
                version: 1,
            };
            repo.insert_rule(ws, &row, ts)?;
            repo.insert_audit(
                ws,
                actor.client_id,
                "rule.create",
                &format!("rule:{}", row.id),
                ts,
            )?;
            let assigned = apply(repo, actor, Some(row.id))?;
            Ok(SavedRule {
                rule: view(repo, ws, &row)?,
                assigned,
            })
        }))
    }

    pub fn update_rule(&self, actor: &Actor, id: Id, patch: RulePatch) -> Result<SavedRule> {
        user_only(actor)?;
        let words = patch.words.as_deref().map(clean_words).transpose()?;
        let known = self.known_fields(actor)?;
        let ws = actor.workspace_id();
        self.notify(self.store.write(|repo| {
            let mut row = repo.get_rule(ws, id)?.ok_or(Error::NotFound)?;
            check_version(patch.version, row.version)?;
            if let Some(words) = &words {
                row.words = serde_json::to_string(words).map_err(Error::internal)?;
            }
            if let Some(target) = &patch.target {
                let r = topics::resolve(repo, actor, target, &known)?;
                row.field_id = r.field;
                row.topic_id = r.topic;
            }
            row.version += 1;
            let ts = now();
            repo.update_rule(ws, &row, ts)?;
            repo.insert_audit(
                ws,
                actor.client_id,
                "rule.update",
                &format!("rule:{id}"),
                ts,
            )?;
            let assigned = apply(repo, actor, Some(id))?;
            Ok(SavedRule {
                rule: view(repo, ws, &row)?,
                assigned,
            })
        }))
    }

    /// Eine gelöschte Regel lässt vorhandene Zuordnungen stehen.
    pub fn delete_rule(&self, actor: &Actor, id: Id, version: Option<i64>) -> Result<()> {
        user_only(actor)?;
        let ws = actor.workspace_id();
        self.store.write(|repo| {
            let row = repo.get_rule(ws, id)?.ok_or(Error::NotFound)?;
            check_version(version, row.version)?;
            let ts = now();
            repo.delete_rule(ws, id, row.version + 1, ts)?;
            repo.insert_audit(
                ws,
                actor.client_id,
                "rule.delete",
                &format!("rule:{id}"),
                ts,
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(words: &[&str], created: Timestamp) -> (RuleRow, Vec<String>) {
        let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        (
            RuleRow {
                id: Id::new(),
                words: serde_json::to_string(&words).unwrap(),
                field_id: "f".into(),
                topic_id: None,
                created_at: created,
                version: 1,
            },
            words,
        )
    }

    #[test]
    fn whole_words_only_longest_wins_then_older() {
        let (short, long, twin) = (
            rule(&["Zelt"], 1),
            rule(&["Schlafsack", "Hering"], 2),
            rule(&["Zelt"], 3),
        );
        let all = [short.clone(), long.clone(), twin];
        // Ganze Wörter, ohne Groß-/Kleinschreibung, in Titel und Text.
        assert!(best_rule(&all, "Mein Zeltplatz", "kein Treffer").is_none());
        assert_eq!(best_rule(&all, "ZELT", "").unwrap().id, short.0.id);
        // Das längste passende Wort gewinnt.
        assert_eq!(
            best_rule(&all, "Zelt", "und ein Schlafsack.").unwrap().id,
            long.0.id
        );
        // Gleich lang: die ältere Regel.
        let a = [rule(&["Gartentor"], 5), rule(&["Gartenzaun"], 4)];
        assert_eq!(
            best_rule(&a, "Gartentor und Gartenzaun", "").unwrap().id,
            a[1].0.id
        );
        let b = [rule(&["Zelt"], 9), rule(&["Boot"], 8)];
        assert_eq!(best_rule(&b, "Zelt", "Boot").unwrap().id, b[1].0.id);
    }

    #[test]
    fn word_cleaning() {
        assert_eq!(
            clean_words(&["  Zelt ".into(), "zelt".into(), "Neu  Wort".into()]).unwrap(),
            ["Zelt", "Neu Wort"]
        );
        assert!(clean_words(&[]).is_err());
        assert!(clean_words(&["".into()]).is_err());
        assert!(clean_words(&(0..21).map(|i| format!("w{i}")).collect::<Vec<_>>()).is_err());
        assert!(contains_word(&tokens("Ein Neu Wort hier"), "neu wort"));
    }
}
