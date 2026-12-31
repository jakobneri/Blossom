-- ADR 0033: Blossom baut Felder um (zusammenlegen, teilen, auflösen). Jeder Umbau steht hier mit
-- Begründung (`summary`) und allem, was zum Zurücknehmen nötig ist (`undo`). Nur hinzufügend.
CREATE TABLE IF NOT EXISTS field_reshape (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES workspace (id),
    kind        TEXT NOT NULL CHECK (kind IN ('merge', 'split', 'dissolve')),
    summary     TEXT NOT NULL,
    undo        TEXT NOT NULL,
    signature   TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    undone_at   INTEGER
) STRICT;
CREATE INDEX IF NOT EXISTS field_reshape_owner ON field_reshape (owner_id, created_at DESC);
