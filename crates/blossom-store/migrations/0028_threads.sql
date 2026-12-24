-- Agent-Threads in Teams (ADR 0031): Gespräche im Team-Workspace, in denen Mitglieder schreiben
-- und ihre Agenten auf Ruf antworten. Nur hinzufügend, alle Tabellen mit workspace_id.
CREATE TABLE IF NOT EXISTS thread (
    id              BLOB PRIMARY KEY,
    workspace_id    BLOB NOT NULL REFERENCES workspace (id),
    title           TEXT NOT NULL,
    status          TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done')),
    created_by      BLOB NOT NULL REFERENCES user (id),
    created_at      INTEGER NOT NULL,
    last_message_at INTEGER NOT NULL,
    version         INTEGER NOT NULL DEFAULT 1
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS thread_workspace ON thread (workspace_id, last_message_at);

-- Nachrichten werden nur angehängt. `author_client` ist nur bei Agenten gesetzt.
CREATE TABLE IF NOT EXISTS thread_message (
    id            BLOB PRIMARY KEY,
    thread_id     BLOB NOT NULL REFERENCES thread (id),
    workspace_id  BLOB NOT NULL REFERENCES workspace (id),
    author_user   BLOB NOT NULL REFERENCES user (id),
    author_client BLOB,
    body_md       TEXT NOT NULL,
    reply_to      BLOB,
    created_at    INTEGER NOT NULL,
    deleted_at    INTEGER
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS thread_message_thread ON thread_message (thread_id, created_at);

-- Gelesen-Marke je Nutzer und Thread.
CREATE TABLE IF NOT EXISTS thread_read (
    user_id      BLOB NOT NULL REFERENCES user (id),
    thread_id    BLOB NOT NULL REFERENCES thread (id),
    last_read_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, thread_id)
) STRICT, WITHOUT ROWID;

-- Ruf an einen Agenten (je Nachricht und Verbindung eine Zeile). Mehrere Agenten verschiedener
-- Besitzer können in einer Nachricht gerufen werden. `owner_id` ist der Besitzer des Agenten:
-- nur er bestätigt, wenn der Ruf von jemand anderem kommt.
CREATE TABLE IF NOT EXISTS thread_call (
    id           BLOB PRIMARY KEY,
    thread_id    BLOB NOT NULL REFERENCES thread (id),
    workspace_id BLOB NOT NULL REFERENCES workspace (id),
    message_id   BLOB NOT NULL REFERENCES thread_message (id),
    client_id    BLOB NOT NULL,
    agent_name   TEXT NOT NULL,
    owner_id     BLOB NOT NULL REFERENCES user (id),
    requested_by BLOB NOT NULL REFERENCES user (id),
    status       TEXT NOT NULL DEFAULT 'pending'
                 CHECK (status IN ('pending', 'approved', 'done', 'denied')),
    created_at   INTEGER NOT NULL,
    decided_at   INTEGER
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS thread_call_thread ON thread_call (thread_id, created_at);
CREATE INDEX IF NOT EXISTS thread_call_owner ON thread_call (owner_id, status);
CREATE INDEX IF NOT EXISTS thread_call_client ON thread_call (client_id, status);

-- Wer eine Agenten-Verbindung rufen darf. Fehlt die Zeile, gilt `owner` (nur der Besitzer
-- selbst, andere lösen eine Anfrage beim Besitzer aus).
CREATE TABLE IF NOT EXISTS agent_wake_policy (
    client_id  BLOB PRIMARY KEY,
    wake_by    TEXT NOT NULL CHECK (wake_by IN ('owner', 'members', 'off')),
    updated_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
