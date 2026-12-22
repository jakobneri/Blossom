-- S1b: Rechte je Agent, Standard für neue Agenten und Sperre von Einträgen.
-- Nur hinzufügend: neue Tabellen, nichts Bestehendes wird verändert. Wiederholbar
-- (IF NOT EXISTS). Eine ältere Serverversion startet auf dieser Datenbank nicht mehr
-- (Rollback per Snapshot).

-- Rechte eines Clients als JSON (`blossom_domain::Rights`); kein Eintrag heißt „offen“.
CREATE TABLE IF NOT EXISTS client_right (
    client_id   BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL,
    rights      TEXT NOT NULL,
    version     INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS client_right_owner ON client_right (owner_id);

-- Vorlage: Ein neuer Agent startet mit einer Kopie. Vorhandene Clients ändert sie nie.
CREATE TABLE IF NOT EXISTS default_right (
    owner_id    BLOB PRIMARY KEY,
    rights      TEXT NOT NULL,
    version     INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- Vom Nutzer per Knopf gesperrte Einträge. Ein Eintrag hier heißt gesperrt.
CREATE TABLE IF NOT EXISTS entry_lock (
    kind       TEXT NOT NULL CHECK (kind IN ('note', 'knowledge')),
    entry_id   BLOB NOT NULL,
    owner_id   BLOB NOT NULL,
    locked_at  INTEGER NOT NULL,
    PRIMARY KEY (kind, entry_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS entry_lock_owner ON entry_lock (owner_id);
