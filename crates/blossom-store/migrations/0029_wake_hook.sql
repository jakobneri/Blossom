-- Agent-Threads, Stufe 2 (ADR 0031): Wecker per Webhook.
-- Das Geheimnis zum Signieren liegt verschlüsselt (Schlüssel `remote.key`), nie im Klartext.
CREATE TABLE IF NOT EXISTS agent_wake_hook (
    client_id  BLOB PRIMARY KEY,
    url        TEXT NOT NULL,
    secret_enc BLOB NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- Ergebnis der Zustellung je Ruf (ein Eintrag, wird bei Wiederholungen überschrieben).
CREATE TABLE IF NOT EXISTS thread_wake (
    call_id  BLOB PRIMARY KEY REFERENCES thread_call (id),
    status   TEXT NOT NULL CHECK (status IN ('sent', 'failed')),
    attempts INTEGER NOT NULL,
    at       INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
