//! Rechte je Agent und Sperre von Einträgen (S1b, `docs/neu/vertrag.md`).
//!
//! Rechte schränken die Scopes eines Agenten nur ein. Sie werden beim Anmelden in den
//! `Actor` geladen; `Actor::has` und `require` prüfen sie an jeder Stelle der
//! Service-Schicht, also für REST und MCP gleichermaßen. Die Sperre setzt und hebt nur der
//! Nutzer auf; Agenten stoßen auf `Error::Locked`.

use std::collections::BTreeMap;

use blossom_domain::{Actor, Id, Rights, Timestamp, ValidationError, now};
use blossom_store::{EntityKind, Repo};
use serde::{Deserialize, Serialize};

use crate::{
    Error, LockedEntry, Result, Service, audit, error::check_version, neu::EntryKind,
    server_config::is_user,
};

const MAX_WORKSPACES: usize = 100;
const MAX_FIELDS_PER_WORKSPACE: usize = 200;
const MAX_FIELD_ID_LEN: usize = 64;
/// Höchstens so viele Einträge in einer Sammel-Sperre.
pub const MAX_LOCK_BATCH: usize = 200;

/// Rechte eines Clients mit Version und Zeit.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct ClientRights {
    #[schema(value_type = Option<String>)]
    pub client_id: Option<Id>,
    pub name: String,
    pub version: i64,
    #[schema(value_type = Option<i64>)]
    pub updated_at: Option<Timestamp>,
    #[serde(flatten)]
    pub rights: Rights,
}

/// Vorlage für neue Agenten.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct DefaultRights {
    pub version: i64,
    #[schema(value_type = Option<i64>)]
    pub updated_at: Option<Timestamp>,
    #[serde(flatten)]
    pub rights: Rights,
}

/// `PUT`-Body: ersetzt alle Rechte, fehlende Schlüssel gelten als Standard.
#[derive(Debug, Clone, Default, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RightsUpdate {
    /// Erwartete aktuelle Version; bei Abweichung 409.
    pub version: Option<i64>,
    pub read: Option<bool>,
    pub save: Option<bool>,
    pub delete: Option<bool>,
    pub settings: Option<bool>,
    pub fields: Option<BTreeMap<String, Vec<String>>>,
    pub unassigned: Option<bool>,
}

impl RightsUpdate {
    fn into_rights(self) -> Result<Rights> {
        let open = Rights::open();
        let rights = Rights {
            read: self.read.unwrap_or(open.read),
            save: self.save.unwrap_or(open.save),
            delete: self.delete.unwrap_or(open.delete),
            settings: self.settings.unwrap_or(open.settings),
            fields: self.fields.unwrap_or_default(),
            unassigned: self.unassigned.unwrap_or(open.unassigned),
        };
        validate(&rights)?;
        // Noch nicht durchgesetzt (Sichtbarkeit je Feld folgt): lieber ablehnen, als dem
        // Nutzer eine Beschränkung vorzuspiegeln, die nicht greift.
        if !rights.fields.is_empty() || !rights.unassigned {
            return Err(Error::Validation(ValidationError::new(
                "fields",
                "visible fields and unassigned entries are not available yet",
            )));
        }
        Ok(rights)
    }
}

fn validate(r: &Rights) -> Result<()> {
    let bad = |m: String| Error::Validation(ValidationError::new("fields", m));
    if r.fields.len() > MAX_WORKSPACES {
        return Err(bad(format!("at most {MAX_WORKSPACES} workspaces")));
    }
    for (ws, list) in &r.fields {
        if ws.parse::<Id>().is_err() {
            return Err(bad(format!("{ws:?} is not a workspace id")));
        }
        if list.len() > MAX_FIELDS_PER_WORKSPACE {
            return Err(bad(format!(
                "at most {MAX_FIELDS_PER_WORKSPACE} fields per workspace"
            )));
        }
        if list
            .iter()
            .any(|f| f.is_empty() || f.len() > MAX_FIELD_ID_LEN)
        {
            return Err(bad(format!(
                "field ids must be 1-{MAX_FIELD_ID_LEN} characters"
            )));
        }
    }
    Ok(())
}

fn parse_rights(json: &str) -> Rights {
    // Eine unlesbare gespeicherte Zeile darf nie mehr öffnen als gewollt: Lesen, Speichern
    // und Löschen sind dann zu, damit ein Fehler auf der sicheren Seite landet.
    serde_json::from_str(json).unwrap_or(Rights {
        read: false,
        save: false,
        delete: false,
        settings: false,
        fields: BTreeMap::new(),
        unassigned: false,
    })
}

/// Rechte eines Clients laden; ohne Zeile sind sie offen.
pub(crate) fn load_rights(repo: &Repo<'_>, client: Id) -> Result<(Rights, i64, Option<Timestamp>)> {
    Ok(match repo.get_client_rights(client)? {
        Some((json, v, ts)) => (parse_rights(&json), v, Some(ts)),
        None => (Rights::open(), 0, None),
    })
}

/// Antwort auf Sperren und Entsperren.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct LockState {
    pub kind: EntryKind,
    #[schema(value_type = String)]
    pub id: Id,
    pub version: i64,
    pub locked: bool,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct LockRef {
    pub kind: EntryKind,
    #[schema(value_type = String)]
    pub id: Id,
    pub version: Option<i64>,
}

fn require_user(actor: &Actor) -> Result<()> {
    if is_user(actor) {
        Ok(())
    } else {
        Err(Error::UserOnly)
    }
}

/// Wirft `Error::Locked`, wenn ein Agent einen gesperrten Eintrag anfasst. Der Nutzer ist nie
/// gesperrt. Läuft in der Schreib-Transaktion, nach der Sichtbarkeit und vor der Version.
pub(crate) fn ensure_unlocked(
    repo: &Repo<'_>,
    actor: &Actor,
    entries: &[(EntryKind, Id)],
) -> Result<()> {
    if is_user(actor) || entries.is_empty() {
        return Ok(());
    }
    let pairs: Vec<(&str, Id)> = entries.iter().map(|(k, id)| (k.as_str(), *id)).collect();
    let locked = repo.locked_among(actor.owner_id, &pairs)?;
    if locked.is_empty() {
        return Ok(());
    }
    Err(Error::Locked {
        entries: locked
            .into_iter()
            .map(|(kind, id)| LockedEntry { kind, id })
            .collect(),
    })
}

/// Setzt oder hebt die Sperre auf; zählt `version` hoch, ohne Inhalt und `updated_at` zu ändern.
fn set_lock(
    repo: &Repo<'_>,
    actor: &Actor,
    r: &LockRef,
    locked: bool,
) -> Result<(LockState, bool)> {
    let owner = actor.owner_id;
    let kind = r.kind.as_str();
    let state = |version, locked| LockState {
        kind: r.kind,
        id: r.id,
        version,
        locked,
    };
    let ts = now();
    match r.kind {
        EntryKind::Note => {
            let mut note = repo
                .get_note(owner, r.id)?
                .filter(|n| n.deleted_at.is_none())
                .ok_or(Error::NotFound)?;
            check_version(r.version, note.version)?;
            if !repo.set_entry_lock(owner, kind, r.id, locked, ts)? {
                return Ok((state(note.version, locked), false));
            }
            note.version += 1;
            repo.update_note(owner, &note)?;
            audit::record(
                repo,
                actor,
                EntityKind::Note,
                r.id,
                note.version,
                &note,
                if locked { "lock" } else { "unlock" },
                ts,
            )?;
            Ok((state(note.version, locked), true))
        }
        EntryKind::Knowledge => {
            let mut k = repo
                .get_knowledge(owner, r.id)?
                .filter(|k| k.deleted_at.is_none())
                .ok_or(Error::NotFound)?;
            check_version(r.version, k.version)?;
            if !repo.set_entry_lock(owner, kind, r.id, locked, ts)? {
                return Ok((state(k.version, locked), false));
            }
            k.version += 1;
            repo.update_knowledge(owner, &k)?;
            audit::record(
                repo,
                actor,
                EntityKind::Knowledge,
                r.id,
                k.version,
                &k,
                if locked { "lock" } else { "unlock" },
                ts,
            )?;
            Ok((state(k.version, locked), true))
        }
    }
}

impl Service {
    /// Rechte eines Clients. Nur Nutzer.
    pub fn client_rights(&self, actor: &Actor, client: Id) -> Result<ClientRights> {
        require_user(actor)?;
        self.store.read(|repo| {
            let row = repo
                .get_client(actor.owner_id, client)?
                .ok_or(Error::NotFound)?;
            let (rights, version, updated_at) = load_rights(repo, client)?;
            Ok(ClientRights {
                client_id: Some(client),
                name: row.name,
                version,
                updated_at,
                rights,
            })
        })
    }

    /// Die eigenen Rechte, schreibgeschützt. Für Nutzer sind alle Rechte offen.
    pub fn my_rights(&self, actor: &Actor) -> Result<ClientRights> {
        let Some(client) = actor.client_id else {
            return Ok(ClientRights {
                client_id: None,
                name: String::new(),
                version: 0,
                updated_at: None,
                rights: actor.rights.clone(),
            });
        };
        self.store.read(|repo| {
            let name = repo
                .get_client(actor.owner_id, client)?
                .map(|c| c.name)
                .unwrap_or_default();
            let (_, version, updated_at) = load_rights(repo, client)?;
            Ok(ClientRights {
                client_id: Some(client),
                name,
                version,
                updated_at,
                rights: if is_user(actor) {
                    Rights::open()
                } else {
                    actor.rights.clone()
                },
            })
        })
    }

    /// Ersetzt alle Rechte eines Clients. Nur Nutzer; `version` wird geprüft.
    pub fn set_client_rights(
        &self,
        actor: &Actor,
        client: Id,
        update: RightsUpdate,
    ) -> Result<ClientRights> {
        require_user(actor)?;
        let expected = update.version;
        let rights = update.into_rights()?;
        self.store.write(|repo| {
            let row = repo
                .get_client(actor.owner_id, client)?
                .ok_or(Error::NotFound)?;
            let (_, version, _) = load_rights(repo, client)?;
            check_version(expected, version)?;
            let (version, ts) = (version + 1, now());
            let json = serde_json::to_string(&rights).map_err(Error::internal)?;
            repo.put_client_rights(actor.owner_id, client, &json, version, ts)?;
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "client.rights",
                &format!("client:{client}"),
                ts,
            )?;
            Ok(ClientRights {
                client_id: Some(client),
                name: row.name,
                version,
                updated_at: Some(ts),
                rights,
            })
        })
    }

    /// Vorlage für neue Agenten. Nur Nutzer.
    pub fn default_rights(&self, actor: &Actor) -> Result<DefaultRights> {
        require_user(actor)?;
        self.store.read(|repo| {
            Ok(match repo.get_default_rights(actor.owner_id)? {
                Some((json, version, ts)) => DefaultRights {
                    version,
                    updated_at: Some(ts),
                    rights: parse_rights(&json),
                },
                None => DefaultRights {
                    version: 0,
                    updated_at: None,
                    rights: Rights::open(),
                },
            })
        })
    }

    pub fn set_default_rights(&self, actor: &Actor, update: RightsUpdate) -> Result<DefaultRights> {
        require_user(actor)?;
        let expected = update.version;
        let rights = update.into_rights()?;
        self.store.write(|repo| {
            let version = repo
                .get_default_rights(actor.owner_id)?
                .map_or(0, |(_, v, _)| v);
            check_version(expected, version)?;
            let (version, ts) = (version + 1, now());
            let json = serde_json::to_string(&rights).map_err(Error::internal)?;
            repo.put_default_rights(actor.owner_id, &json, version, ts)?;
            repo.insert_audit(
                actor.owner_id,
                actor.client_id,
                "client.rights_default",
                "client:default",
                ts,
            )?;
            Ok(DefaultRights {
                version,
                updated_at: Some(ts),
                rights,
            })
        })
    }

    /// Sperrt einen Eintrag. Nur Nutzer.
    pub fn lock_entry(&self, actor: &Actor, r: LockRef) -> Result<LockState> {
        require_user(actor)?;
        self.notify(
            self.store
                .write(|repo| Ok(set_lock(repo, actor, &r, true)?.0)),
        )
    }

    pub fn unlock_entry(&self, actor: &Actor, r: LockRef) -> Result<LockState> {
        require_user(actor)?;
        self.notify(
            self.store
                .write(|repo| Ok(set_lock(repo, actor, &r, false)?.0)),
        )
    }

    /// Sperrt oder entsperrt bis zu 200 Einträge, alle oder keiner. Liefert die Zahl der
    /// tatsächlich geänderten.
    pub fn lock_entries(&self, actor: &Actor, items: Vec<LockRef>, locked: bool) -> Result<usize> {
        require_user(actor)?;
        if items.is_empty() || items.len() > MAX_LOCK_BATCH {
            return Err(Error::Validation(ValidationError::new(
                "items",
                format!("1 to {MAX_LOCK_BATCH} items"),
            )));
        }
        self.store.write(|repo| {
            let mut changed = 0;
            for r in &items {
                if set_lock(repo, actor, r, locked)?.1 {
                    changed += 1;
                }
            }
            Ok(changed)
        })
    }
}
