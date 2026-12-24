-- Business F7 (Spec §8): Ein Agent darf Einträge nicht selbst zwischen Workspaces übertragen,
-- er schlägt es vor, der Nutzer übernimmt oder lehnt ab. Titel und Namen sind Momentaufnahmen.
CREATE TABLE IF NOT EXISTS share_proposal (
    id            BLOB PRIMARY KEY,
    user_id       BLOB NOT NULL REFERENCES user (id),
    client_id     BLOB,
    agent_name    TEXT NOT NULL,
    src_workspace BLOB NOT NULL REFERENCES workspace (id),
    src_name      TEXT NOT NULL,
    dst_workspace BLOB NOT NULL REFERENCES workspace (id),
    dst_name      TEXT NOT NULL,
    kind          TEXT NOT NULL CHECK (kind IN ('note', 'knowledge')),
    entry_id      BLOB NOT NULL,
    mode          TEXT NOT NULL CHECK (mode IN ('copy', 'move')),
    title         TEXT NOT NULL,
    excerpt       TEXT NOT NULL,
    entry_version INTEGER NOT NULL,
    status        TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'accepted', 'rejected')),
    created_at    INTEGER NOT NULL,
    decided_at    INTEGER
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS share_proposal_user ON share_proposal (user_id, status, created_at);
