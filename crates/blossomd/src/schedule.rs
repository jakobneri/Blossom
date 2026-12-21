//! Zeitpläne für Auto-Backup und Auto-Update (Einstellungen → Zeitpläne, ADR 0025).
//!
//! Liegen als `<data_dir>/schedule.json` (nicht geheim). Die Uhrzeit gilt in der Ortszeit des
//! Browsers, mit dem sie gespeichert wurde (`utc_offset_min`); ohne Zeitzonendatenbank
//! verschiebt sie sich bei Sommer-/Winterzeit um eine Stunde, bis man neu speichert.
//! Die Scheduler schlafen bis zur nächsten Fälligkeit und wachen bei Änderungen
//! (`subscribe`), es gibt kein Polling.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use blossom_service::Service;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::guard;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const MINUTE_MS: i64 = 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Daily,
    Weekly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub enabled: bool,
    pub every: Every,
    /// 0 = Montag … 6 = Sonntag (nur bei `weekly`).
    pub weekday: u8,
    /// Minuten seit Mitternacht, Ortszeit.
    pub minute: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedules {
    pub backup: Slot,
    pub update: Slot,
    /// Abweichung der Ortszeit von UTC in Minuten (Browser beim Speichern).
    pub utc_offset_min: i32,
    /// Letzte Änderung (ms); Auto-Update zählt ab hier, nicht rückwirkend.
    #[serde(default)]
    pub saved_at: i64,
}

impl Default for Schedules {
    fn default() -> Self {
        Self {
            backup: Slot {
                enabled: true,
                every: Every::Daily,
                weekday: 0,
                minute: 3 * 60,
            },
            update: Slot {
                enabled: false,
                every: Every::Weekly,
                weekday: 6,
                minute: 4 * 60,
            },
            utc_offset_min: 0,
            saved_at: 0,
        }
    }
}

impl Schedules {
    fn validate(&self) -> Result<(), &'static str> {
        for s in [&self.backup, &self.update] {
            if s.weekday > 6 {
                return Err("weekday must be 0..6");
            }
            if s.minute >= 1440 {
                return Err("minute must be 0..1439");
            }
        }
        if !(-840..=840).contains(&self.utc_offset_min) {
            return Err("utc_offset_min out of range");
        }
        Ok(())
    }
}

/// Erster geplanter Zeitpunkt (ms, UTC) nach `after_ms`.
pub fn next_run_after(sched: &Schedules, slot: &Slot, after_ms: i64) -> i64 {
    let off = i64::from(sched.utc_offset_min) * MINUTE_MS;
    let local = after_ms + off;
    let day_start = local.div_euclid(DAY_MS) * DAY_MS;
    for d in 0..=7 {
        let cand = day_start + d * DAY_MS + i64::from(slot.minute) * MINUTE_MS;
        // 1970-01-01 war ein Donnerstag (Montag = 0 → Donnerstag = 3).
        let weekday = (cand.div_euclid(DAY_MS) + 3).rem_euclid(7);
        let day_ok = slot.every == Every::Daily || weekday == i64::from(slot.weekday);
        if cand > local && day_ok {
            return cand - off;
        }
    }
    // Unerreichbar (7 Tage decken jeden Wochentag ab); sicherheitshalber morgen.
    after_ms + DAY_MS
}

pub struct ScheduleStore {
    path: PathBuf,
    data: Mutex<Schedules>,
    tx: watch::Sender<u64>,
}

impl std::fmt::Debug for ScheduleStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScheduleStore")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl ScheduleStore {
    pub fn load(data_dir: &Path) -> Arc<Self> {
        let path = data_dir.join("schedule.json");
        let data = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Schedules>(&t).ok())
            .filter(|s| s.validate().is_ok())
            .unwrap_or_default();
        Arc::new(Self {
            path,
            data: Mutex::new(data),
            tx: watch::channel(0).0,
        })
    }

    pub fn get(&self) -> Schedules {
        self.data.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Meldet sich, wenn jemand die Zeitpläne speichert.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.tx.subscribe()
    }

    fn set(&self, mut next: Schedules) -> std::io::Result<Schedules> {
        next.saved_at = blossom_service::domain::now();
        let text = serde_json::to_string_pretty(&next).map_err(std::io::Error::other)?;
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)?;
        *self.data.lock().unwrap_or_else(|e| e.into_inner()) = next.clone();
        self.tx.send_modify(|n| *n += 1);
        Ok(next)
    }
}

#[derive(Clone)]
struct Ctx {
    service: Arc<Service>,
    store: Arc<ScheduleStore>,
}

pub fn router(service: Arc<Service>, store: Arc<ScheduleStore>) -> Router {
    Router::new()
        .route("/api/v1/schedule", get(read).put(write))
        .with_state(Ctx { service, store })
}

async fn read(State(c): State<Ctx>, headers: HeaderMap) -> Response {
    if let Err(r) = guard::authorize(&c.service, &headers, false).await {
        return r;
    }
    ([(header::CACHE_CONTROL, "no-store")], Json(c.store.get())).into_response()
}

async fn write(State(c): State<Ctx>, headers: HeaderMap, Json(req): Json<Schedules>) -> Response {
    if let Err(r) = guard::authorize(&c.service, &headers, true).await {
        return r;
    }
    if let Err(m) = req.validate() {
        return guard::err(StatusCode::UNPROCESSABLE_ENTITY, "invalid", m);
    }
    match c.store.set(req) {
        Ok(s) => ([(header::CACHE_CONTROL, "no-store")], Json(s)).into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "saving schedule failed");
            guard::err(
                StatusCode::CONFLICT,
                "not_writable",
                "Zeitplan konnte nicht gespeichert werden.",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 60 * MINUTE_MS;

    fn sched(offset: i32) -> Schedules {
        Schedules {
            utc_offset_min: offset,
            ..Schedules::default()
        }
    }

    fn daily(minute: u16) -> Slot {
        Slot {
            enabled: true,
            every: Every::Daily,
            weekday: 0,
            minute,
        }
    }

    #[test]
    fn daily_picks_next_occurrence() {
        let s = sched(0);
        // 1970-01-02 00:00 UTC; 03:00 am selben Tag ist als Nächstes dran.
        assert_eq!(next_run_after(&s, &daily(180), DAY_MS), DAY_MS + 3 * H);
        // Genau zur geplanten Zeit zählt der nächste Tag.
        assert_eq!(
            next_run_after(&s, &daily(180), DAY_MS + 3 * H),
            2 * DAY_MS + 3 * H
        );
    }

    #[test]
    fn local_offset_shifts_utc_time() {
        // 03:00 in UTC+1 ist 02:00 UTC.
        let s = sched(60);
        assert_eq!(next_run_after(&s, &daily(180), DAY_MS), DAY_MS + 2 * H);
        // UTC-5: 03:00 lokal ist 08:00 UTC.
        let s = sched(-300);
        assert_eq!(next_run_after(&s, &daily(180), DAY_MS), DAY_MS + 8 * H);
    }

    #[test]
    fn weekly_hits_the_chosen_weekday() {
        let s = sched(0);
        // Tag 0 (1970-01-01) war Donnerstag (3); Sonntag (6) ist Tag 3.
        let slot = Slot {
            enabled: true,
            every: Every::Weekly,
            weekday: 6,
            minute: 240,
        };
        assert_eq!(next_run_after(&s, &slot, 0), 3 * DAY_MS + 4 * H);
        // Danach genau eine Woche später.
        assert_eq!(
            next_run_after(&s, &slot, 3 * DAY_MS + 4 * H),
            10 * DAY_MS + 4 * H
        );
    }

    #[test]
    fn validation_rejects_bad_values() {
        let mut s = Schedules::default();
        assert!(s.validate().is_ok());
        s.backup.minute = 1440;
        assert!(s.validate().is_err());
        s.backup.minute = 0;
        s.update.weekday = 7;
        assert!(s.validate().is_err());
        s.update.weekday = 0;
        s.utc_offset_min = 900;
        assert!(s.validate().is_err());
    }
}
