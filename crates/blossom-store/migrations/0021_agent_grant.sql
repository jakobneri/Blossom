-- Business B4 (ADR 0021): Agenten arbeiten nur in Team-Workspaces, die der Nutzer für diese
-- Verbindung freigibt, und das Team kann Agenten das Schreiben verbieten. Nur hinzufügend.
CREATE TABLE IF NOT EXISTS agent_grant (
    client_id     BLOB NOT NULL,
    workspace_id  BLOB NOT NULL REFERENCES workspace (id),
    granted_at    INTEGER NOT NULL,
    PRIMARY KEY (client_id, workspace_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS agent_grant_workspace ON agent_grant (workspace_id);

-- Team-Richtlinie. Fehlt die Zeile, gilt der Standard (agent_write = on).
CREATE TABLE IF NOT EXISTS workspace_policy (
    workspace_id  BLOB PRIMARY KEY REFERENCES workspace (id),
    agent_write   TEXT NOT NULL DEFAULT 'on' CHECK (agent_write IN ('on', 'off')),
    updated_at    INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
