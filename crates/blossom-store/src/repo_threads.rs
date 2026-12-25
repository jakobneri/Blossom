//! Agent-Threads in Teams (ADR 0031): Threads, Nachrichten, Rufe an Agenten, Weck-Richtlinie.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadRow {
    pub id: Id,
    pub workspace_id: Id,
    pub title: String,
    pub status: String,
    pub created_by: Id,
    pub created_at: Timestamp,
    pub last_message_at: Timestamp,
    pub version: i64,
    /// Nachrichten, die der Betrachter noch nicht gelesen hat (nur bei Listen und Detail).
    pub unread: i64,
    pub messages: i64,
    /// Rufe an Agenten, die noch auf die Antwort oder Bestätigung warten.
    pub open_calls: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRow {
    pub id: Id,
    pub thread_id: Id,
    pub workspace_id: Id,
    pub author_user: Id,
    pub author_client: Option<Id>,
    pub body_md: String,
    pub reply_to: Option<Id>,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallRow {
    pub id: Id,
    pub thread_id: Id,
    pub workspace_id: Id,
    pub message_id: Id,
    pub client_id: Id,
    pub agent_name: String,
    pub owner_id: Id,
    pub requested_by: Id,
    pub status: String,
    pub created_at: Timestamp,
}

/// Eine Agenten-Verbindung, die in einem Team arbeiten darf, mit ihrer Weck-Richtlinie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadAgentRow {
    pub client_id: Id,
    pub name: String,
    pub owner_id: Id,
    pub owner_name: String,
    pub wake_by: String,
}

const THREAD_COLS: &str = "t.id, t.workspace_id, t.title, t.status, t.created_by, t.created_at,
    t.last_message_at, t.version,
    (SELECT count(*) FROM thread_message m WHERE m.thread_id = t.id AND m.deleted_at IS NULL
        AND m.created_at > COALESCE((SELECT r.last_read_at FROM thread_read r
                                      WHERE r.user_id = ?1 AND r.thread_id = t.id), 0)
        AND NOT (m.author_user = ?1 AND m.author_client IS NULL)),
    (SELECT count(*) FROM thread_message m WHERE m.thread_id = t.id AND m.deleted_at IS NULL),
    (SELECT count(*) FROM thread_call c WHERE c.thread_id = t.id AND c.status IN ('pending', 'approved'))";

fn thread_row(r: &Row<'_>) -> rusqlite::Result<ThreadRow> {
    Ok(ThreadRow {
        id: id_at(r, 0)?,
        workspace_id: id_at(r, 1)?,
        title: r.get(2)?,
        status: r.get(3)?,
        created_by: id_at(r, 4)?,
        created_at: r.get(5)?,
        last_message_at: r.get(6)?,
        version: r.get(7)?,
        unread: r.get(8)?,
        messages: r.get(9)?,
        open_calls: r.get(10)?,
    })
}

const MESSAGE_COLS: &str =
    "id, thread_id, workspace_id, author_user, author_client, body_md, reply_to, created_at";

fn message_row(r: &Row<'_>) -> rusqlite::Result<MessageRow> {
    let client: Option<Vec<u8>> = r.get(4)?;
    let reply: Option<Vec<u8>> = r.get(6)?;
    Ok(MessageRow {
        id: id_at(r, 0)?,
        thread_id: id_at(r, 1)?,
        workspace_id: id_at(r, 2)?,
        author_user: id_at(r, 3)?,
        author_client: client.as_deref().and_then(Id::from_slice),
        body_md: r.get(5)?,
        reply_to: reply.as_deref().and_then(Id::from_slice),
        created_at: r.get(7)?,
    })
}

const CALL_COLS: &str = "id, thread_id, workspace_id, message_id, client_id, agent_name, owner_id,
    requested_by, status, created_at";

fn call_row(r: &Row<'_>) -> rusqlite::Result<CallRow> {
    Ok(CallRow {
        id: id_at(r, 0)?,
        thread_id: id_at(r, 1)?,
        workspace_id: id_at(r, 2)?,
        message_id: id_at(r, 3)?,
        client_id: id_at(r, 4)?,
        agent_name: r.get(5)?,
        owner_id: id_at(r, 6)?,
        requested_by: id_at(r, 7)?,
        status: r.get(8)?,
        created_at: r.get(9)?,
    })
}

impl Repo<'_> {
    pub fn insert_thread(&self, t: &ThreadRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO thread (id, workspace_id, title, status, created_by, created_at, last_message_at, version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                blob(&t.id),
                blob(&t.workspace_id),
                t.title,
                t.status,
                blob(&t.created_by),
                t.created_at,
                t.last_message_at,
                t.version
            ],
        )?;
        Ok(())
    }

    /// Ein Thread des Workspaces mit Zahlen aus Sicht von `viewer`.
    pub fn get_thread(&self, ws: Id, viewer: Id, id: Id) -> Result<Option<ThreadRow>> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {THREAD_COLS} FROM thread t WHERE t.workspace_id = ?2 AND t.id = ?3"
                ),
                params![blob(&viewer), blob(&ws), blob(&id)],
                thread_row,
            )
            .optional()?)
    }

    /// Threads, zuletzt geschriebene zuerst. `status` filtert, wenn gesetzt.
    pub fn list_threads(
        &self,
        ws: Id,
        viewer: Id,
        status: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ThreadRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {THREAD_COLS} FROM thread t WHERE t.workspace_id = ?2 AND (?3 IS NULL OR t.status = ?3)
             ORDER BY t.last_message_at DESC, t.id DESC LIMIT ?4"
        ))?;
        let rows = stmt.query_map(params![blob(&viewer), blob(&ws), status, limit], thread_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Setzt Titel und Status; die Version steigt.
    pub fn update_thread(
        &self,
        ws: Id,
        id: Id,
        title: &str,
        status: &str,
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE thread SET title = ?3, status = ?4, version = version + 1, last_message_at = max(last_message_at, ?5)
             WHERE workspace_id = ?1 AND id = ?2",
            params![blob(&ws), blob(&id), title, status, ts],
        )?;
        Ok(())
    }

    pub fn insert_message(&self, m: &MessageRow) -> Result<()> {
        self.conn.execute(
            &format!("INSERT INTO thread_message ({MESSAGE_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"),
            params![
                blob(&m.id),
                blob(&m.thread_id),
                blob(&m.workspace_id),
                blob(&m.author_user),
                opt_blob(&m.author_client),
                m.body_md,
                opt_blob(&m.reply_to),
                m.created_at
            ],
        )?;
        self.conn.execute(
            "UPDATE thread SET last_message_at = max(last_message_at, ?2) WHERE id = ?1",
            params![blob(&m.thread_id), m.created_at],
        )?;
        Ok(())
    }

    /// Nachrichten eines Threads, älteste zuerst, ab `after` (ausschließlich, ms).
    pub fn thread_messages(
        &self,
        thread: Id,
        after: Option<Timestamp>,
        limit: i64,
    ) -> Result<Vec<MessageRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {MESSAGE_COLS} FROM thread_message
             WHERE thread_id = ?1 AND deleted_at IS NULL AND created_at > ?2
             ORDER BY created_at, id LIMIT ?3"
        ))?;
        let rows = stmt.query_map(
            params![blob(&thread), after.unwrap_or(0), limit],
            message_row,
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn thread_message(&self, thread: Id, id: Id) -> Result<Option<MessageRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {MESSAGE_COLS} FROM thread_message WHERE thread_id = ?1 AND id = ?2 AND deleted_at IS NULL"),
                params![blob(&thread), blob(&id)],
                message_row,
            )
            .optional()?)
    }

    pub fn mark_thread_read(&self, user: Id, thread: Id, ts: Timestamp) -> Result<()> {
        self.conn.execute(
            "INSERT INTO thread_read (user_id, thread_id, last_read_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (user_id, thread_id) DO UPDATE SET last_read_at = max(last_read_at, excluded.last_read_at)",
            params![blob(&user), blob(&thread), ts],
        )?;
        Ok(())
    }

    /// Anzeigename eines Nutzers: Name, sonst Teil der E-Mail vor dem `@`.
    pub fn user_label(&self, user: Id) -> Result<String> {
        Ok(self
            .conn
            .query_row(
                "SELECT COALESCE(NULLIF(name, ''),
                        CASE WHEN instr(email, '@') > 1 THEN substr(email, 1, instr(email, '@') - 1) ELSE email END)
                   FROM user WHERE id = ?1",
                [blob(&user)],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten()
            .unwrap_or_default())
    }

    /// Name und Besitzer einer Agent-Verbindung (nur Art `agent`).
    pub fn agent_client(&self, client: Id) -> Result<Option<(String, Id)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT name, owner_id FROM client WHERE id = ?1 AND kind = 'agent'",
                [blob(&client)],
                |r| Ok((r.get(0)?, id_at(r, 1)?)),
            )
            .optional()?)
    }

    pub fn wake_policy(&self, client: Id) -> Result<String> {
        Ok(self
            .conn
            .query_row(
                "SELECT wake_by FROM agent_wake_policy WHERE client_id = ?1",
                [blob(&client)],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| "owner".to_owned()))
    }

    pub fn set_wake_policy(&self, client: Id, wake_by: &str, ts: Timestamp) -> Result<()> {
        self.conn.execute(
            "INSERT INTO agent_wake_policy (client_id, wake_by, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (client_id) DO UPDATE SET wake_by = excluded.wake_by, updated_at = excluded.updated_at",
            params![blob(&client), wake_by, ts],
        )?;
        Ok(())
    }

    /// Agent-Verbindungen mit Freigabe für das Team, mit Besitzer und Weck-Richtlinie.
    pub fn thread_agents(&self, ws: Id) -> Result<Vec<ThreadAgentRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.id, c.name, c.owner_id,
                    COALESCE(NULLIF(u.name, ''),
                        CASE WHEN instr(u.email, '@') > 1 THEN substr(u.email, 1, instr(u.email, '@') - 1) ELSE u.email END),
                    COALESCE(p.wake_by, 'owner')
               FROM agent_grant g
               JOIN client c ON c.id = g.client_id AND c.kind = 'agent'
               JOIN user u ON u.id = c.owner_id
               JOIN membership m ON m.workspace_id = g.workspace_id AND m.user_id = c.owner_id AND m.status = 'active'
               LEFT JOIN agent_wake_policy p ON p.client_id = c.id
              WHERE g.workspace_id = ?1
              ORDER BY c.name, c.id",
        )?;
        let rows = stmt.query_map([blob(&ws)], |r| {
            Ok(ThreadAgentRow {
                client_id: id_at(r, 0)?,
                name: r.get(1)?,
                owner_id: id_at(r, 2)?,
                owner_name: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                wake_by: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn insert_call(&self, c: &CallRow) -> Result<()> {
        self.conn.execute(
            &format!("INSERT INTO thread_call ({CALL_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"),
            params![
                blob(&c.id),
                blob(&c.thread_id),
                blob(&c.workspace_id),
                blob(&c.message_id),
                blob(&c.client_id),
                c.agent_name,
                blob(&c.owner_id),
                blob(&c.requested_by),
                c.status,
                c.created_at
            ],
        )?;
        Ok(())
    }

    pub fn call(&self, id: Id) -> Result<Option<CallRow>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {CALL_COLS} FROM thread_call WHERE id = ?1"),
                [blob(&id)],
                call_row,
            )
            .optional()?)
    }

    pub fn thread_calls(&self, thread: Id) -> Result<Vec<CallRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CALL_COLS} FROM thread_call WHERE thread_id = ?1 ORDER BY created_at, id"
        ))?;
        let rows = stmt.query_map([blob(&thread)], call_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Rufe mit Status `status` an Agenten dieses Besitzers, neueste zuerst.
    pub fn owner_calls(&self, owner: Id, status: &str) -> Result<Vec<CallRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CALL_COLS} FROM thread_call WHERE owner_id = ?1 AND status = ?2 ORDER BY created_at DESC LIMIT 100"
        ))?;
        let rows = stmt.query_map(params![blob(&owner), status], call_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Bestätigte Rufe an eine Verbindung im Workspace, älteste zuerst.
    pub fn client_calls(&self, client: Id, ws: Id, status: &str) -> Result<Vec<CallRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {CALL_COLS} FROM thread_call WHERE client_id = ?1 AND workspace_id = ?2 AND status = ?3
             ORDER BY created_at, id LIMIT 100"
        ))?;
        let rows = stmt.query_map(params![blob(&client), blob(&ws), status], call_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Entscheidet einen offenen Ruf atomar. `false`, wenn er nicht mehr im Ausgangsstatus ist.
    pub fn claim_call(&self, id: Id, from: &str, to: &str, ts: Timestamp) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE thread_call SET status = ?3, decided_at = ?4 WHERE id = ?1 AND status = ?2",
            params![blob(&id), from, to, ts],
        )? == 1)
    }

    /// Schließt alle bestätigten Rufe der Verbindung in diesem Thread ab.
    pub fn finish_calls(&self, thread: Id, client: Id, ts: Timestamp) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE thread_call SET status = 'done', decided_at = ?3
             WHERE thread_id = ?1 AND client_id = ?2 AND status = 'approved'",
            params![blob(&thread), blob(&client), ts],
        )?)
    }

    /// Ob es für Verbindung und Thread einen bestätigten Ruf gibt, der nicht älter als `since` ist.
    pub fn has_approved_call(&self, thread: Id, client: Id, since: Timestamp) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM thread_call WHERE thread_id = ?1 AND client_id = ?2
                             AND status = 'approved' AND created_at >= ?3)",
            params![blob(&thread), blob(&client), since],
            |r| r.get(0),
        )?)
    }

    /// Rufe an die Verbindung in diesem Thread seit `since`, gleich welcher Status (für das Limit).
    pub fn count_calls_since(&self, thread: Id, client: Id, since: Timestamp) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT count(*) FROM thread_call WHERE thread_id = ?1 AND client_id = ?2 AND created_at >= ?3",
            params![blob(&thread), blob(&client), since],
            |r| r.get(0),
        )?)
    }

    /// Workspaces, in denen die Verbindung einen bestätigten, noch nicht beantworteten Ruf hat,
    /// der nicht älter als `since` ist.
    pub fn open_call_workspaces(&self, client: Id, since: Timestamp) -> Result<Vec<Id>> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT workspace_id FROM thread_call
             WHERE client_id = ?1 AND status = 'approved' AND created_at >= ?2",
        )?;
        let rows = stmt.query_map(params![blob(&client), since], |r| id_at(r, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Gibt es in diesem Thread schon einen offenen Ruf (wartend oder bestätigt) an die Verbindung?
    pub fn has_open_call(&self, thread: Id, client: Id) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM thread_call WHERE thread_id = ?1 AND client_id = ?2
                             AND status IN ('pending', 'approved'))",
            params![blob(&thread), blob(&client)],
            |r| r.get(0),
        )?)
    }
}

/// Weck-Empfänger einer Verbindung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WakeHookRow {
    pub client_id: Id,
    pub url: String,
    pub secret_enc: Vec<u8>,
}

impl Repo<'_> {
    pub fn wake_hook(&self, client: Id) -> Result<Option<WakeHookRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT url, secret_enc FROM agent_wake_hook WHERE client_id = ?1",
                [blob(&client)],
                |r| {
                    Ok(WakeHookRow {
                        client_id: client,
                        url: r.get(0)?,
                        secret_enc: r.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn set_wake_hook(
        &self,
        client: Id,
        url: &str,
        secret_enc: &[u8],
        ts: Timestamp,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO agent_wake_hook (client_id, url, secret_enc, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (client_id) DO UPDATE SET url = excluded.url, secret_enc = excluded.secret_enc,
                                                    updated_at = excluded.updated_at",
            params![blob(&client), url, secret_enc, ts],
        )?;
        Ok(())
    }

    pub fn clear_wake_hook(&self, client: Id) -> Result<()> {
        self.conn.execute(
            "DELETE FROM agent_wake_hook WHERE client_id = ?1",
            [blob(&client)],
        )?;
        Ok(())
    }

    pub fn record_wake(&self, call: Id, status: &str, attempts: i64, ts: Timestamp) -> Result<()> {
        self.conn.execute(
            "INSERT INTO thread_wake (call_id, status, attempts, at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (call_id) DO UPDATE SET status = excluded.status, attempts = excluded.attempts, at = excluded.at",
            params![blob(&call), status, attempts, ts],
        )?;
        Ok(())
    }

    /// Zustellstand der Rufe eines Threads: `(Ruf, Status)`.
    pub fn thread_wakes(&self, thread: Id) -> Result<Vec<(Id, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT w.call_id, w.status FROM thread_wake w JOIN thread_call c ON c.id = w.call_id
             WHERE c.thread_id = ?1",
        )?;
        let rows = stmt.query_map([blob(&thread)], |r| Ok((id_at(r, 0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
