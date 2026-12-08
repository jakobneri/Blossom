-- Nutzer-Einstellungen als TOML-Datei je Besitzer (ADR 0012). Leere Zeile = alles Standard.
CREATE TABLE IF NOT EXISTS user_settings (
    owner_id    BLOB PRIMARY KEY REFERENCES user (id),
    body        TEXT NOT NULL,
    version     INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT;

-- Revisionen um `settings` erweitern (entity_id = owner_id).
CREATE TABLE revision_new (
    id           BLOB PRIMARY KEY,
    owner_id     BLOB NOT NULL REFERENCES user (id),
    entity_kind  TEXT NOT NULL CHECK (entity_kind IN ('note', 'knowledge', 'entity', 'folder', 'edge', 'code_graph', 'settings')),
    entity_id    BLOB NOT NULL,
    version      INTEGER NOT NULL,
    snapshot     TEXT NOT NULL,
    client_id    BLOB REFERENCES client (id),
    ts           INTEGER NOT NULL,
    UNIQUE (entity_kind, entity_id, version)
) STRICT;
INSERT INTO revision_new SELECT * FROM revision;
DROP TABLE revision;
ALTER TABLE revision_new RENAME TO revision;
