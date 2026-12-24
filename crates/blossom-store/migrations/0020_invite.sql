-- Business B3c: Einladungen in Team-Workspaces (ADR 0021). Nur hinzufügend.
-- Der Token steht nur als SHA-256-Hash in der Datenbank; wer ihn besitzt, kann einmal beitreten.
CREATE TABLE IF NOT EXISTS invite (
    id            BLOB PRIMARY KEY,
    workspace_id  BLOB NOT NULL REFERENCES workspace (id),
    email         TEXT,
    role          TEXT NOT NULL CHECK (role IN ('guest', 'member', 'admin')),
    token_hash    BLOB NOT NULL UNIQUE,
    created_by    BLOB NOT NULL REFERENCES user (id),
    created_at    INTEGER NOT NULL,
    expires_at    INTEGER NOT NULL,
    used_by       BLOB REFERENCES user (id),
    used_at       INTEGER
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS invite_workspace ON invite (workspace_id);
