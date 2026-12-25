//! Wecker per Webhook (ADR 0031, Stufe 2).
//!
//! Wird ein Ruf bestätigt, meldet Blossom das an die Adresse, die der Besitzer des Agenten
//! eingetragen hat. Die Meldung enthält nur Kennungen, nie Text aus dem Thread. Der Empfänger
//! startet den Agenten, der Thread und Auftrag selbst per MCP holt. Die Zustellung läuft
//! ereignisgesteuert: der Service gibt einen [`WakeJob`] an den Worker von `blossomd`, der ihn
//! mit Wiederholungen sendet. Ohne Worker, ohne Schlüsseldatei oder ohne Adresse passiert nichts.

use blossom_domain::{Actor, Id, now};
use blossom_store::CallRow;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{
    Error, Result, Service,
    remote::{aad, open, seal},
    server_config::is_user,
};

/// Ein Auftrag an den Zustell-Worker.
#[derive(Debug, Clone)]
pub struct WakeJob {
    pub call_id: Id,
    pub url: String,
    pub secret: String,
    pub payload: Vec<u8>,
}

/// Das Geheimnis zum Prüfen der Signatur; es wird nur beim Anlegen gezeigt.
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct WakeHookCreated {
    pub url: String,
    pub secret: String,
}

fn invalid(field: &'static str, msg: &str) -> Error {
    Error::Validation(blossom_domain::ValidationError::new(field, msg))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// HMAC-SHA256 nach RFC 2104.
pub(crate) fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// Signatur-Header: `sha256=` und HMAC über `<Zeitstempel>.<Body>`.
pub fn wake_signature(secret: &str, timestamp: i64, body: &[u8]) -> String {
    let mut msg = format!("{timestamp}.").into_bytes();
    msg.extend_from_slice(body);
    format!("sha256={}", hex(&hmac_sha256(secret.as_bytes(), &msg)))
}

#[derive(Serialize)]
struct Payload<'a> {
    event: &'a str,
    call_id: String,
    thread_id: String,
    workspace_id: String,
    workspace: String,
    message_id: String,
    agent: &'a str,
    called_at: i64,
}

impl Service {
    /// Der Worker, der Weck-Aufträge sendet (`blossomd`). Ohne ihn werden keine gesendet. `false`
    /// heißt: die Warteschlange ist voll, der Auftrag wird als fehlgeschlagen verbucht.
    pub fn with_wake_worker(mut self, f: impl Fn(WakeJob) -> bool + Send + Sync + 'static) -> Self {
        self.wake = Some(std::sync::Arc::new(f));
        self
    }

    /// Meldet bestätigte Rufe an die Weck-Adressen. Fehler stören den Aufrufer nicht.
    pub(crate) fn dispatch_wakes(&self, calls: &[CallRow]) {
        let (Some(wake), Ok(cfg)) = (&self.wake, self.remote_config()) else {
            return;
        };
        for c in calls.iter().filter(|c| c.status == "approved") {
            let job = self.store.read(|repo| {
                let Some(hook) = repo.wake_hook(c.client_id)? else {
                    return Ok::<_, Error>(None);
                };
                // Eine entzogene Freigabe wird nicht mehr geweckt.
                if !repo.agent_granted(c.client_id, c.workspace_id)? {
                    return Ok(None);
                }
                let secret = open(&cfg.key, &aad(c.owner_id, c.client_id), &hook.secret_enc)?;
                let slug = repo
                    .workspace_by_id(c.workspace_id)?
                    .map(|w| w.slug)
                    .unwrap_or_default();
                let payload = serde_json::to_vec(&Payload {
                    event: "thread.call",
                    call_id: c.id.to_string(),
                    thread_id: c.thread_id.to_string(),
                    workspace_id: c.workspace_id.to_string(),
                    workspace: slug,
                    message_id: c.message_id.to_string(),
                    agent: &c.agent_name,
                    called_at: c.created_at,
                })
                .map_err(Error::internal)?;
                Ok(Some(WakeJob {
                    call_id: c.id,
                    url: hook.url,
                    secret,
                    payload,
                }))
            });
            match job {
                Ok(Some(job)) => {
                    let id = job.call_id;
                    if !wake(job) {
                        tracing::warn!(call = %id, "wake queue is full");
                        let _ = self.record_wake(id, false, 0);
                    }
                }
                Ok(None) => {}
                Err(e) => tracing::warn!(error = %e, "could not prepare a wake job"),
            }
        }
    }

    /// Sendet einen Weck-Auftrag einmal. Erfolg ist ein Status 2xx.
    pub fn deliver_wake(&self, job: &WakeJob) -> Result<()> {
        let allow_local = self.remote_config()?.allow_local;
        let ts = now() / 1000;
        let headers = [
            ("X-Blossom-Event", "thread.call".to_owned()),
            ("X-Blossom-Delivery", job.call_id.to_string()),
            ("X-Blossom-Timestamp", ts.to_string()),
            (
                "X-Blossom-Signature",
                wake_signature(&job.secret, ts, &job.payload),
            ),
        ];
        let status =
            blossom_ingest::post_json(&job.url, &headers, job.payload.clone(), allow_local)
                .map_err(|e| Error::Upstream(e.to_string()))?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(Error::Upstream(format!("the address answered {status}")))
        }
    }

    /// Hält fest, ob die Zustellung geklappt hat.
    pub fn record_wake(&self, call: Id, ok: bool, attempts: i64) -> Result<()> {
        let ts = now();
        self.store.write(|repo| {
            let Some(c) = repo.call(call)? else {
                return Ok::<_, Error>(());
            };
            repo.record_wake(call, if ok { "sent" } else { "failed" }, attempts, ts)?;
            repo.insert_audit(
                c.workspace_id,
                None,
                if ok {
                    "thread.wake.sent"
                } else {
                    "thread.wake.failed"
                },
                &format!("{}:{}:{attempts}", c.thread_id, c.client_id),
                ts,
            )?;
            Ok::<_, Error>(())
        })
    }

    /// Trägt die Weck-Adresse einer eigenen Agent-Verbindung ein und erzeugt ein neues
    /// Geheimnis zum Signieren. Nur der Besitzer, nur mit Schlüsseldatei.
    pub fn set_wake_hook(&self, actor: &Actor, client: Id, url: &str) -> Result<WakeHookCreated> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let cfg = self.remote_config()?;
        let url = blossom_ingest::normalize_hook_url(url, cfg.allow_local)
            .map_err(|e| invalid("url", &e.to_string()))?;
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).map_err(Error::internal)?;
        let secret = hex(&raw);
        let ts = now();
        self.store.write(|repo| {
            let me = crate::neu::reader(repo, actor)?;
            repo.get_client(me, client)?
                .filter(|c| c.kind == "agent")
                .ok_or(Error::NotFound)?;
            let enc = seal(&cfg.key, &aad(me, client), &secret)?;
            repo.set_wake_hook(client, &url, &enc, ts)?;
            repo.insert_audit(
                me,
                actor.client_id,
                "thread.wake_hook.set",
                &client.to_string(),
                ts,
            )?;
            Ok::<_, Error>(())
        })?;
        Ok(WakeHookCreated { url, secret })
    }

    /// Entfernt die Weck-Adresse. Nur der Besitzer.
    pub fn clear_wake_hook(&self, actor: &Actor, client: Id) -> Result<()> {
        if !is_user(actor) {
            return Err(Error::UserOnly);
        }
        let ts = now();
        self.store.write(|repo| {
            let me = crate::neu::reader(repo, actor)?;
            repo.get_client(me, client)?
                .filter(|c| c.kind == "agent")
                .ok_or(Error::NotFound)?;
            repo.clear_wake_hook(client)?;
            repo.insert_audit(
                me,
                actor.client_id,
                "thread.wake_hook.clear",
                &client.to_string(),
                ts,
            )?;
            Ok::<_, Error>(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_matches_rfc_4231() {
        // Testfall 2 und Testfall 6 (Schlüssel länger als der Block).
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex(&hmac_sha256(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }
}
