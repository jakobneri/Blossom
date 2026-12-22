//! Auswertung der Messwerte für `/stats` (ADR 0005).

use std::collections::HashMap;

use blossom_domain::{Actor, Id, Scope, Timestamp, now};
use blossom_store::MetricRow;
use serde::Serialize;

use crate::{EmbedModelState, Result, Service, metrics::day_of, require};

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 86_400_000;
const LIST: usize = 20;

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct StatsReport {
    pub days: u32,
    pub since: Timestamp,
    pub generated_at: Timestamp,
    /// `false`: Statistik ist in der Config abgeschaltet.
    pub enabled: bool,
    pub overview: Overview,
    /// Zeitreihe: stündlich bei 1 Tag, sonst täglich.
    pub timeline: Vec<Bucket>,
    /// REST und Login, je Route.
    pub endpoints: Vec<Timing>,
    /// MCP, je Tool.
    pub tools: Vec<Timing>,
    pub search: SearchStats,
    pub embed: EmbedStats,
    pub clients: Vec<ClientUsage>,
    pub growth: Growth,
    /// Ältere, verdichtete Tageswerte (alle Arten zusammen).
    pub history: Vec<HistoryDay>,
}

#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct Overview {
    pub requests: u64,
    pub errors: u64,
    pub mcp_calls: u64,
    pub searches: u64,
    pub p50_ms: f64,
    pub p95_ms: f64,
}

#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct Bucket {
    pub ts: Timestamp,
    pub requests: u64,
    pub errors: u64,
    pub mcp_calls: u64,
    pub searches: u64,
    pub p95_ms: f64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct Timing {
    pub name: String,
    pub count: u64,
    pub errors: u64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct SearchStats {
    pub count: u64,
    pub avg_query_chars: f64,
    pub avg_hits: f64,
    /// Anteil der Suchen ohne Treffer (0..1).
    pub zero_hit_rate: f64,
    /// Suchen, bei denen Vektoren mitgesucht haben.
    pub with_vectors: u64,
    /// Anteil davon, bei denen Vektoren mindestens einen Treffer beigesteuert haben,
    /// den die Volltextsuche nicht gefunden hat (0..1).
    pub vector_help_rate: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub recent: Vec<QueryEntry>,
    pub top: Vec<QueryCount>,
    pub zero_hits: Vec<QueryCount>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct QueryEntry {
    pub ts: Timestamp,
    pub text: String,
    pub hits: i64,
    pub vector_hits: i64,
    pub ms: f64,
    pub client: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct QueryCount {
    pub text: String,
    pub count: u64,
}

#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct EmbedStats {
    /// `disabled`, `unloaded`, `loaded` oder `failed`.
    pub state: String,
    pub loads: u64,
    pub load_failures: u64,
    pub avg_load_ms: f64,
    pub unloads: u64,
    /// Höchster gemessener RSS (nach Laden, Batches, Entladen).
    pub max_rss_bytes: Option<i64>,
    /// RSS nach dem letzten Entladen.
    pub last_unload_rss_bytes: Option<i64>,
    pub batches: u64,
    pub chunks: u64,
    pub embed_ms_total: f64,
    pub ms_per_chunk: f64,
    pub coverage: Option<(i64, i64)>,
    /// Dubletten-Schutz bei `add_knowledge`: Prüfungen, verhinderte Dubletten,
    /// davon nur über Embeddings erkannt.
    pub duplicate_checks: u64,
    pub duplicates_prevented: u64,
    pub duplicates_by_embedding: u64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ClientUsage {
    pub client_id: Option<Id>,
    pub name: String,
    pub requests: u64,
    pub mcp_calls: u64,
    pub searches: u64,
    pub errors: u64,
    pub last_seen: Option<Timestamp>,
}

#[derive(Debug, Clone, Default, Serialize, utoipa::ToSchema)]
pub struct Growth {
    pub notes: i64,
    pub knowledge: i64,
    pub entities: i64,
    pub edges: i64,
    pub per_day: Vec<GrowthDay>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct GrowthDay {
    pub day: Timestamp,
    pub notes: i64,
    pub knowledge: i64,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct HistoryDay {
    pub day: Timestamp,
    pub requests: i64,
    pub errors: i64,
}

fn ms(us: i64) -> f64 {
    (us as f64 / 100.0).round() / 10.0
}

/// Perzentil (0..1) aus unsortierten Dauern in µs, Ergebnis in ms.
fn pct(durations: &mut [i64], p: f64) -> f64 {
    if durations.is_empty() {
        return 0.0;
    }
    durations.sort_unstable();
    let idx = ((durations.len() as f64 - 1.0) * p).round() as usize;
    ms(durations[idx])
}

fn timings<'a>(rows: impl Iterator<Item = &'a MetricRow>) -> Vec<Timing> {
    let mut by: HashMap<&str, (Vec<i64>, u64)> = HashMap::new();
    for r in rows {
        let e = by.entry(r.name.as_str()).or_default();
        e.0.push(r.duration_us);
        e.1 += u64::from(!r.ok);
    }
    let mut out: Vec<Timing> = by
        .into_iter()
        .map(|(name, (mut d, errors))| Timing {
            name: name.to_owned(),
            count: d.len() as u64,
            errors,
            p50_ms: pct(&mut d, 0.5),
            p95_ms: pct(&mut d, 0.95),
            max_ms: ms(d.last().copied().unwrap_or(0)),
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    out
}

fn counted(texts: impl Iterator<Item = String>) -> Vec<QueryCount> {
    let mut by: HashMap<String, u64> = HashMap::new();
    for t in texts {
        *by.entry(t).or_default() += 1;
    }
    let mut out: Vec<QueryCount> = by
        .into_iter()
        .map(|(text, count)| QueryCount { text, count })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.text.cmp(&b.text)));
    out.truncate(LIST);
    out
}

impl Service {
    /// Statistik der letzten `days` Tage (1, 7 oder 30). Braucht `stats:read` (oder `admin`).
    pub fn stats(&self, actor: &Actor, days: u32) -> Result<StatsReport> {
        require(actor, Scope::StatsRead)?;
        let days = days.clamp(1, 30);
        let ts = now();
        let since = ts - i64::from(days) * DAY_MS;
        let owner = actor.owner_id;
        let (rows, daily, created, totals, clients) = self.store.read(|repo| {
            Ok::<_, crate::Error>((
                repo.metrics_since(owner, since)?,
                repo.metrics_daily(owner)?,
                repo.created_per_day(owner, day_of(since))?,
                repo.totals(owner)?,
                repo.list_clients(owner)?,
            ))
        })?;
        let names: HashMap<Id, String> = clients.into_iter().map(|c| (c.id, c.name)).collect();
        let client_name = |c: Option<Id>| match c {
            Some(id) => names
                .get(&id)
                .cloned()
                .unwrap_or_else(|| "Gelöschter Client".into()),
            None => "Web".into(),
        };
        let of = |k: &'static str| rows.iter().filter(move |r| r.kind == k);

        // Überblick und Zeitreihe über HTTP-Anfragen (inkl. /mcp).
        let http: Vec<&MetricRow> = of("http").collect();
        let mut all_d: Vec<i64> = http.iter().map(|r| r.duration_us).collect();
        let overview = Overview {
            requests: http.len() as u64,
            errors: http.iter().filter(|r| !r.ok).count() as u64,
            mcp_calls: of("mcp").count() as u64,
            searches: of("search").count() as u64,
            p50_ms: pct(&mut all_d, 0.5),
            p95_ms: pct(&mut all_d, 0.95),
        };
        let step = if days == 1 { HOUR_MS } else { DAY_MS };
        let start = since / step * step;
        let n = ((ts - start) / step + 1) as usize;
        let mut buckets: Vec<(Bucket, Vec<i64>)> = (0..n)
            .map(|i| {
                (
                    Bucket {
                        ts: start + i as i64 * step,
                        ..Bucket::default()
                    },
                    Vec::new(),
                )
            })
            .collect();
        for r in &rows {
            let i = ((r.ts - start) / step) as usize;
            let Some((b, d)) = buckets.get_mut(i) else {
                continue;
            };
            match r.kind.as_str() {
                "http" => {
                    b.requests += 1;
                    b.errors += u64::from(!r.ok);
                    d.push(r.duration_us);
                }
                "mcp" => b.mcp_calls += 1,
                "search" => b.searches += 1,
                _ => {}
            }
        }
        let timeline = buckets
            .into_iter()
            .map(|(mut b, mut d)| {
                b.p95_ms = pct(&mut d, 0.95);
                b
            })
            .collect();

        // Suchen
        let searches: Vec<&MetricRow> = of("search").collect();
        let ok: Vec<&&MetricRow> = searches.iter().filter(|r| r.ok).collect();
        let with_vec: Vec<&&&MetricRow> =
            ok.iter().filter(|r| r.extra.unwrap_or(-1) >= 0).collect();
        let avg = |f: &dyn Fn(&MetricRow) -> f64| {
            if ok.is_empty() {
                0.0
            } else {
                ok.iter().map(|r| f(r)).sum::<f64>() / ok.len() as f64
            }
        };
        let mut sd: Vec<i64> = searches.iter().map(|r| r.duration_us).collect();
        let search = SearchStats {
            count: searches.len() as u64,
            avg_query_chars: (avg(&|r| r.size.unwrap_or(0) as f64) * 10.0).round() / 10.0,
            avg_hits: (avg(&|r| r.hits.unwrap_or(0) as f64) * 10.0).round() / 10.0,
            zero_hit_rate: if ok.is_empty() {
                0.0
            } else {
                ok.iter().filter(|r| r.hits == Some(0)).count() as f64 / ok.len() as f64
            },
            with_vectors: with_vec.len() as u64,
            vector_help_rate: if with_vec.is_empty() {
                0.0
            } else {
                with_vec.iter().filter(|r| r.extra.unwrap_or(0) > 0).count() as f64
                    / with_vec.len() as f64
            },
            p50_ms: pct(&mut sd, 0.5),
            p95_ms: pct(&mut sd, 0.95),
            recent: searches
                .iter()
                .rev()
                .filter_map(|r| {
                    Some(QueryEntry {
                        ts: r.ts,
                        text: r.text.clone()?,
                        hits: r.hits.unwrap_or(0),
                        vector_hits: r.extra.unwrap_or(-1),
                        ms: ms(r.duration_us),
                        client: client_name(r.client_id),
                    })
                })
                .take(50)
                .collect(),
            top: counted(
                searches
                    .iter()
                    .filter_map(|r| r.text.as_ref().map(|t| t.trim().to_lowercase())),
            ),
            zero_hits: counted(
                ok.iter()
                    .filter(|r| r.hits == Some(0))
                    .filter_map(|r| r.text.as_ref().map(|t| t.trim().to_lowercase())),
            ),
        };

        // Embeddings
        let loads: Vec<&MetricRow> = of("embed_load").collect();
        let ok_loads: Vec<&&MetricRow> = loads.iter().filter(|r| r.ok).collect();
        let batches: Vec<&MetricRow> = of("embed_batch").collect();
        let chunks: i64 = batches
            .iter()
            .filter(|r| r.ok)
            .map(|r| r.hits.unwrap_or(0))
            .sum();
        let embed_us: i64 = batches.iter().map(|r| r.duration_us).sum();
        let health = self.health();
        let embed = EmbedStats {
            state: match health.embed_model {
                EmbedModelState::Disabled => "disabled",
                EmbedModelState::Unloaded => "unloaded",
                EmbedModelState::Loaded => "loaded",
                EmbedModelState::Failed => "failed",
            }
            .into(),
            loads: ok_loads.len() as u64,
            load_failures: (loads.len() - ok_loads.len()) as u64,
            avg_load_ms: if ok_loads.is_empty() {
                0.0
            } else {
                ms(ok_loads.iter().map(|r| r.duration_us).sum::<i64>() / ok_loads.len() as i64)
            },
            unloads: of("embed_unload").count() as u64,
            max_rss_bytes: rows
                .iter()
                .filter(|r| r.kind.starts_with("embed_"))
                .filter_map(|r| r.size)
                .max(),
            last_unload_rss_bytes: of("embed_unload").filter_map(|r| r.size).next_back(),
            batches: batches.len() as u64,
            chunks: chunks as u64,
            embed_ms_total: ms(embed_us),
            ms_per_chunk: if chunks > 0 {
                ms(embed_us / chunks)
            } else {
                0.0
            },
            coverage: health.embedded_chunks,
            duplicate_checks: of("dedupe").count() as u64,
            duplicates_prevented: of("dedupe").filter(|r| r.hits == Some(1)).count() as u64,
            duplicates_by_embedding: of("dedupe").filter(|r| r.name == "embedding").count() as u64,
        };

        // Clients
        let mut usage: HashMap<Option<Id>, ClientUsage> = HashMap::new();
        for r in rows
            .iter()
            .filter(|r| matches!(r.kind.as_str(), "http" | "mcp" | "search"))
        {
            let u = usage.entry(r.client_id).or_insert_with(|| ClientUsage {
                client_id: r.client_id,
                name: client_name(r.client_id),
                requests: 0,
                mcp_calls: 0,
                searches: 0,
                errors: 0,
                last_seen: None,
            });
            match r.kind.as_str() {
                "http" => {
                    u.requests += 1;
                    u.errors += u64::from(!r.ok);
                }
                "mcp" => u.mcp_calls += 1,
                _ => u.searches += 1,
            }
            u.last_seen = Some(u.last_seen.map_or(r.ts, |l| l.max(r.ts)));
        }
        let mut clients: Vec<ClientUsage> = usage.into_values().collect();
        clients.sort_by(|a, b| {
            b.requests
                .cmp(&a.requests)
                .then_with(|| a.name.cmp(&b.name))
        });

        let mut history: HashMap<i64, (i64, i64)> = HashMap::new();
        for d in daily.iter().filter(|d| d.kind == "http") {
            let e = history.entry(d.day).or_default();
            e.0 += d.count;
            e.1 += d.errors;
        }
        let mut history: Vec<HistoryDay> = history
            .into_iter()
            .map(|(day, (requests, errors))| HistoryDay {
                day,
                requests,
                errors,
            })
            .collect();
        history.sort_by_key(|h| h.day);

        // Suchtexte sind Sache des Nutzers: ein eingeschränkter Agent sieht nur Zahlen.
        let mut search = search;
        if crate::visibility::restricted(actor) {
            search.recent.clear();
            search.top.clear();
            search.zero_hits.clear();
        }
        Ok(StatsReport {
            days,
            since,
            generated_at: ts,
            enabled: self.metrics_enabled(),
            overview,
            timeline,
            endpoints: timings(of("http")),
            tools: timings(of("mcp")),
            search,
            embed,
            clients,
            growth: Growth {
                notes: totals[0],
                knowledge: totals[1],
                entities: totals[2],
                edges: totals[3],
                per_day: created
                    .into_iter()
                    .map(|(day, notes, knowledge)| GrowthDay {
                        day,
                        notes,
                        knowledge,
                    })
                    .collect(),
            },
            history,
        })
    }
}
