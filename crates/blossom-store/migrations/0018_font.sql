-- Eigene Schriften je Nutzer (S1b). Die Datei liegt in der Datenbank (höchstens 1 MB),
-- damit Backup und Snapshot sie mitnehmen. Gespeichert wird unter der ID, nie unter dem Namen.
CREATE TABLE IF NOT EXISTS font (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES workspace (id),
    name        TEXT NOT NULL,
    name_key    TEXT NOT NULL,
    format      TEXT NOT NULL CHECK (format IN ('woff2', 'woff', 'ttf', 'otf')),
    size        INTEGER NOT NULL,
    data        BLOB NOT NULL,
    created_at  INTEGER NOT NULL,
    UNIQUE (owner_id, name_key)
) STRICT;
