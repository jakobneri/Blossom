-- Business B5 (ADR 0030): Freigabe eines Agenten für ein Team einer verbundenen Instanz.
-- Je Freigabe ein eigener Agent-Token der fremden Instanz, verschlüsselt. Nur hinzufügend.
CREATE TABLE IF NOT EXISTS remote_agent_grant (
    client_id       BLOB NOT NULL,
    remote_id       BLOB NOT NULL REFERENCES remote_instance (id),
    workspace_slug  TEXT NOT NULL,
    token_enc       BLOB NOT NULL,
    created_at      INTEGER NOT NULL,
    PRIMARY KEY (client_id, remote_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS remote_agent_grant_remote ON remote_agent_grant (remote_id);
