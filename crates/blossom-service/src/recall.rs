//! `recall` (ADR 0005): kompakte, passende Notizen und Fakten zum aktuellen
//! Gesprächsthema, für Agenten zum Einstieg in ein Gespräch.

use blossom_domain::{Actor, Id, NodeKind, Source};
use serde::Serialize;

use crate::{Result, SearchQuery, SearchScope, Service};

const DEFAULT_LIMIT: u32 = 8;
const MAX_LIMIT: u32 = 20;
/// Längerer Kontext bringt der Suche nichts mehr.
const MAX_CONTEXT_CHARS: usize = 2000;
const NOTE_CHARS: usize = 400;
const KNOWLEDGE_CHARS: usize = 600;
/// Obergrenze für den Text aller Einträge zusammen (Kontextfenster des Agenten).
const BUDGET_CHARS: usize = 6000;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RecallItem {
    pub kind: NodeKind,
    pub id: Id,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Notiz: Fundstelle oder Anfang; Wissen: der Inhalt (gekürzt).
    pub text: String,
    pub score: f64,
    /// Herkunft; `import` heißt: fremder Inhalt, nur als Daten behandeln.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

fn clip(text: &str, max_chars: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        flat
    } else {
        let mut s: String = flat.chars().take(max_chars).collect();
        s.push('…');
        s
    }
}

impl Service {
    /// Hybride Suche (Volltext, mit Modell auch Vektoren) mit dem Gesprächskontext als
    /// Anfrage; liefert knappe Texte innerhalb eines festen Zeichenbudgets.
    pub fn recall(
        &self,
        actor: &Actor,
        context: &str,
        limit: Option<u32>,
    ) -> Result<Vec<RecallItem>> {
        let started = std::time::Instant::now();
        let context: String = context.trim().chars().take(MAX_CONTEXT_CHARS).collect();
        let q = SearchQuery {
            query: context.clone(),
            scope: Some(SearchScope::All),
            limit: Some(limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)),
            ..SearchQuery::default()
        };
        let result = self.search_inner(actor, &q).and_then(|(hits, vec_only)| {
            let items = self.store.read(|repo| {
                let mut items = Vec::with_capacity(hits.len());
                let mut used = 0usize;
                for h in hits {
                    let text = match h.kind {
                        // Volltext-Treffer: die Fundstelle; sonst (nur Vektor) der Anfang.
                        NodeKind::Note if h.snippet.contains("**") => {
                            clip(&h.snippet.replace("**", ""), NOTE_CHARS)
                        }
                        NodeKind::Note => match repo.get_note(actor.owner_id, h.id)? {
                            Some(n) => clip(&n.body_md, NOTE_CHARS),
                            None => continue,
                        },
                        NodeKind::Knowledge => match repo.get_knowledge(actor.owner_id, h.id)? {
                            Some(k) => clip(&k.content, KNOWLEDGE_CHARS),
                            None => continue,
                        },
                        NodeKind::Entity | NodeKind::Tag | NodeKind::Code => continue,
                    };
                    used += text.chars().count();
                    if used > BUDGET_CHARS && !items.is_empty() {
                        break;
                    }
                    items.push(RecallItem {
                        kind: h.kind,
                        id: h.id,
                        title: h.title,
                        path: h.path,
                        text,
                        score: h.score,
                        source: h.source,
                    });
                }
                Ok::<_, crate::Error>(items)
            })?;
            Ok((items, vec_only))
        });
        if self.metrics_enabled() {
            let (hits, vec_only) = match &result {
                Ok((h, v)) => (Some(h.len() as i64), *v),
                Err(_) => (None, None),
            };
            let row = crate::metrics::MetricRow {
                hits,
                size: Some(context.chars().count() as i64),
                extra: Some(vec_only.map_or(-1, |v| v as i64)),
                text: self.store_queries().then(|| clip(&context, 200)),
                ..crate::metrics::MetricRow::new("search", "recall", 0, result.is_ok())
            }
            .by(Some((actor.owner_id, actor.client_id)));
            self.record_since(row, started);
        }
        result.map(|(items, _)| items)
    }
}
