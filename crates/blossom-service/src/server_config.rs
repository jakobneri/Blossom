//! Betriebswerte aus der `config.toml`, die im Betrieb änderbar sind (S1b).
//!
//! Nur eine feste Liste von Schlüsseln ([`SPECS`]); Secrets, Pfade, Ports und Anmeldedaten
//! gehören nie dazu. Die Prüfung der Schlüssel, der Wertebereiche und der Reihenfolge der
//! Schwellen steht hier. Schreiben der Datei und Übernehmen der Werte erledigt ein
//! [`ServerConfigBackend`] (in `blossomd`), ohne Neustart und ohne Polling.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use blossom_domain::{Actor, Scope, Source, ValidationError};
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Service};

/// Ein änderbarer Schlüssel mit Standard und Grenzen.
#[derive(Debug, Clone, Copy)]
pub struct Spec {
    pub key: &'static str,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    /// `ratio`, `seconds` oder `per_minute`.
    pub unit: &'static str,
    /// Nur ganze Zahlen.
    pub integer: bool,
}

/// Die ganze Whitelist. Weitere Schlüssel nur über einen PR, der auch den Vertrag ändert.
pub const SPECS: [Spec; 6] = [
    Spec {
        key: "embed.similar_threshold",
        default: 0.75,
        min: 0.5,
        max: 1.0,
        unit: "ratio",
        integer: false,
    },
    Spec {
        key: "embed.related_threshold",
        default: 0.8,
        min: 0.5,
        max: 1.0,
        unit: "ratio",
        integer: false,
    },
    Spec {
        key: "embed.duplicate_threshold",
        default: 0.95,
        min: 0.5,
        max: 1.0,
        unit: "ratio",
        integer: false,
    },
    Spec {
        key: "embed.unload_after_idle_secs",
        default: 600.0,
        min: 60.0,
        max: 1800.0,
        unit: "seconds",
        integer: true,
    },
    Spec {
        key: "limits.requests_per_minute",
        default: 600.0,
        min: 1.0,
        max: 6000.0,
        unit: "per_minute",
        integer: true,
    },
    Spec {
        key: "limits.auth_requests_per_minute",
        default: 30.0,
        min: 1.0,
        max: 600.0,
        unit: "per_minute",
        integer: true,
    },
];

fn spec(key: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.key == key)
}

/// Ein Schlüssel mit aktuellem Wert für `GET /server-config`.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ServerConfigItem {
    pub key: &'static str,
    pub value: f64,
    /// `true`, wenn der Wert aus der Datei der Oberfläche kommt und die `config.toml` überstimmt.
    pub overridden: bool,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub unit: &'static str,
}

#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ServerConfigPatch {
    /// Schlüssel zu Wert; Ganzzahlen dürfen als `900` oder `900.0` kommen.
    #[serde(default)]
    pub set: BTreeMap<String, f64>,
    /// Schlüssel, die auf den Standard zurückgehen.
    #[serde(default)]
    pub reset: Vec<String>,
}

/// Liest und schreibt die Werte wirklich: Datei atomar schreiben, Werte sofort übernehmen.
pub trait ServerConfigBackend: Send + Sync {
    /// Wirksame Werte aller Schlüssel aus [`SPECS`].
    fn current(&self) -> BTreeMap<&'static str, f64>;
    /// Werte ohne die Überstimmung aus der Oberfläche: `config.toml`, sonst Standard.
    /// Dahin geht ein Schlüssel bei `reset` zurück.
    fn base(&self) -> BTreeMap<&'static str, f64>;
    /// Schlüssel, deren Wert aus der Datei der Oberfläche kommt.
    fn overridden(&self) -> BTreeSet<&'static str>;
    /// `Some(wert)` setzt, `None` entfernt die Überstimmung (es gilt wieder der Basiswert).
    /// Ist die Datei nicht beschreibbar, kommt [`Error::ReadOnly`] und nichts ändert sich.
    fn apply(&self, changes: &BTreeMap<&'static str, Option<f64>>) -> Result<()>;
}

/// Nutzer heißt: Sitzung im Web oder Android, nie ein Agent, mit welchem Scope auch immer.
pub(crate) fn is_user(actor: &Actor) -> bool {
    matches!(actor.source, Source::Web | Source::Android)
}

fn require_instance_admin(actor: &Actor) -> Result<()> {
    if is_user(actor) && actor.has(Scope::Admin) {
        Ok(())
    } else {
        Err(Error::Forbidden(Scope::Admin))
    }
}

fn items(
    values: &BTreeMap<&'static str, f64>,
    overridden: &BTreeSet<&'static str>,
) -> Vec<ServerConfigItem> {
    SPECS
        .iter()
        .map(|s| ServerConfigItem {
            key: s.key,
            value: values.get(s.key).copied().unwrap_or(s.default),
            overridden: overridden.contains(s.key),
            default: s.default,
            min: s.min,
            max: s.max,
            unit: s.unit,
        })
        .collect()
}

/// Prüft `patch` gegen die Whitelist und die Wertebereiche. Gibt die Änderungen zurück.
/// Alle Probleme kommen auf einmal.
fn plan(
    patch: &ServerConfigPatch,
    current: &BTreeMap<&'static str, f64>,
    base: &BTreeMap<&'static str, f64>,
) -> std::result::Result<BTreeMap<&'static str, Option<f64>>, String> {
    let mut problems = Vec::new();
    let mut changes: BTreeMap<&'static str, Option<f64>> = BTreeMap::new();
    for (key, value) in &patch.set {
        let Some(s) = spec(key) else {
            problems.push(format!("{key}: unknown key"));
            continue;
        };
        if !value.is_finite() || *value < s.min || *value > s.max {
            problems.push(format!("{key}: must be between {} and {}", s.min, s.max));
        } else if s.integer && value.fract() != 0.0 {
            problems.push(format!("{key}: must be a whole number"));
        } else {
            changes.insert(s.key, Some(*value));
        }
    }
    let mut seen = BTreeSet::new();
    for key in &patch.reset {
        let Some(s) = spec(key) else {
            problems.push(format!("{key}: unknown key"));
            continue;
        };
        if patch.set.contains_key(key) || !seen.insert(s.key) {
            problems.push(format!("{key}: given more than once"));
            continue;
        }
        changes.insert(s.key, None);
    }
    // Reihenfolge der Schwellen auf dem Ergebnis prüfen.
    let result = |key: &'static str| -> f64 {
        match changes.get(key) {
            Some(Some(v)) => *v,
            Some(None) => base
                .get(key)
                .copied()
                .unwrap_or_else(|| spec(key).map_or(0.0, |s| s.default)),
            None => current
                .get(key)
                .copied()
                .unwrap_or_else(|| spec(key).map_or(0.0, |s| s.default)),
        }
    };
    let touched = [
        "embed.similar_threshold",
        "embed.related_threshold",
        "embed.duplicate_threshold",
    ]
    .iter()
    .any(|k| changes.contains_key(k));
    if touched {
        let (a, b, c) = (
            result("embed.similar_threshold"),
            result("embed.related_threshold"),
            result("embed.duplicate_threshold"),
        );
        if a > b || b > c {
            problems.push("thresholds must satisfy similar <= related <= duplicate".to_owned());
        }
    }
    if problems.is_empty() {
        Ok(changes)
    } else {
        Err(problems.join("; "))
    }
}

impl Service {
    pub fn with_server_config(mut self, backend: Arc<dyn ServerConfigBackend>) -> Self {
        self.server_config = Some(backend);
        self
    }

    /// `GET /server-config`: nur Nutzer mit `admin`, nie ein Agent.
    pub fn server_config(&self, actor: &Actor) -> Result<Vec<ServerConfigItem>> {
        require_instance_admin(actor)?;
        let backend = self.server_config.as_ref().ok_or(Error::NotFound)?;
        Ok(items(&backend.current(), &backend.overridden()))
    }

    /// `PATCH /server-config`: prüft, schreibt, übernimmt sofort und schreibt einen Audit-Eintrag.
    pub fn update_server_config(
        &self,
        actor: &Actor,
        patch: ServerConfigPatch,
    ) -> Result<Vec<ServerConfigItem>> {
        require_instance_admin(actor)?;
        let backend = self.server_config.as_ref().ok_or(Error::NotFound)?;
        let changes = plan(&patch, &backend.current(), &backend.base())
            .map_err(|m| Error::Validation(ValidationError::new("server_config", m)))?;
        if !changes.is_empty() {
            backend.apply(&changes)?;
            let target = changes.keys().copied().collect::<Vec<_>>().join(",");
            let ts = blossom_domain::now();
            self.store.write(|repo| {
                repo.insert_audit(
                    actor.owner_id,
                    actor.client_id,
                    "server_config.update",
                    &target,
                    ts,
                )?;
                Ok::<_, Error>(())
            })?;
        }
        Ok(items(&backend.current(), &backend.overridden()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cur() -> BTreeMap<&'static str, f64> {
        SPECS.iter().map(|s| (s.key, s.default)).collect()
    }

    fn plan2(
        p: &ServerConfigPatch,
        c: &BTreeMap<&'static str, f64>,
    ) -> std::result::Result<BTreeMap<&'static str, Option<f64>>, String> {
        plan(p, c, &cur())
    }

    fn patch(set: &[(&str, f64)], reset: &[&str]) -> ServerConfigPatch {
        ServerConfigPatch {
            set: set.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect(),
            reset: reset.iter().map(|k| (*k).to_owned()).collect(),
        }
    }

    #[test]
    fn whitelist_rejects_secrets_and_paths() {
        for key in [
            "storage.data_dir",
            "auth.secrets_file",
            "server.listen",
            "auth",
            "limits",
            "",
        ] {
            let e = plan2(&patch(&[(key, 1.0)], &[]), &cur()).unwrap_err();
            assert!(e.contains("unknown key"), "{key}: {e}");
            let e = plan2(&patch(&[], &[key]), &cur()).unwrap_err();
            assert!(e.contains("unknown key"), "{key}: {e}");
        }
    }

    #[test]
    fn ranges_and_integers() {
        let e = plan2(
            &patch(
                &[
                    ("limits.auth_requests_per_minute", 0.0),
                    ("embed.unload_after_idle_secs", 0.0),
                    ("embed.duplicate_threshold", 1.5),
                    ("limits.requests_per_minute", 900.5),
                ],
                &[],
            ),
            &cur(),
        )
        .unwrap_err();
        assert_eq!(e.matches(';').count(), 3, "all problems at once: {e}");
        let ok = plan2(
            &patch(&[("limits.requests_per_minute", 900.0)], &[]),
            &cur(),
        )
        .unwrap();
        assert_eq!(ok["limits.requests_per_minute"], Some(900.0));
        assert!(
            plan2(
                &patch(&[("embed.unload_after_idle_secs", f64::NAN)], &[]),
                &cur()
            )
            .is_err()
        );
    }

    #[test]
    fn thresholds_keep_their_order() {
        assert!(plan2(&patch(&[("embed.similar_threshold", 0.9)], &[]), &cur()).is_err());
        assert!(plan2(&patch(&[("embed.duplicate_threshold", 0.7)], &[]), &cur()).is_err());
        assert!(
            plan2(
                &patch(
                    &[
                        ("embed.similar_threshold", 0.6),
                        ("embed.related_threshold", 0.7)
                    ],
                    &[]
                ),
                &cur()
            )
            .is_ok()
        );
        // Zurücksetzen zählt mit dem Standard.
        let mut c = cur();
        c.insert("embed.similar_threshold", 0.5);
        assert!(plan2(&patch(&[], &["embed.similar_threshold"]), &c).is_ok());
    }

    #[test]
    fn set_and_reset_of_one_key_conflict() {
        assert!(
            plan2(
                &patch(
                    &[("limits.requests_per_minute", 700.0)],
                    &["limits.requests_per_minute"]
                ),
                &cur()
            )
            .is_err()
        );
    }
}
