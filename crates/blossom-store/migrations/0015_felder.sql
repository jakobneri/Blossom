-- ADR 0026: Felder, Themen und Gelesen-Marken der neuen Oberfläche.
-- Nur hinzufügend: neue Tabellen, nichts Bestehendes wird verändert. Der Ordnerpfad
-- der Notizen bleibt unberührt, eine ältere Serverversion startet auf dieser Datenbank
-- aber nicht mehr (Rollback per Snapshot, ADR 0026 Punkt 6). Alle Anweisungen sind
-- wiederholbar (IF NOT EXISTS), damit ein Nachziehen nichts kaputt macht.

-- Thema → Feld. Das Thema ist eine Entität; `field_id` ist die stabile ID aus
-- den Einstellungen (`ui.fields`), kein Fremdschlüssel.
CREATE TABLE IF NOT EXISTS topic_field (
    topic_id  BLOB PRIMARY KEY REFERENCES entity (id),
    owner_id  BLOB NOT NULL REFERENCES workspace (id),
    field_id  TEXT NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS topic_field_owner_field ON topic_field (owner_id, field_id);

-- Zuordnung eines Eintrags: entweder ein Thema oder direkt ein Feld, nie beides.
-- Kein Eintrag in dieser Tabelle heißt „nicht zugeordnet“.
CREATE TABLE IF NOT EXISTS entry_placement (
    owner_id    BLOB NOT NULL REFERENCES workspace (id),
    kind        TEXT NOT NULL CHECK (kind IN ('note', 'knowledge')),
    entry_id    BLOB NOT NULL,
    topic_id    BLOB REFERENCES entity (id),
    field_id    TEXT,
    origin      TEXT NOT NULL CHECK (origin IN ('user', 'agent', 'rule', 'suggested', 'derived')),
    confidence  REAL CHECK (confidence IS NULL OR (confidence >= 0 AND confidence <= 1)),
    updated_at  INTEGER NOT NULL,
    PRIMARY KEY (kind, entry_id),
    CHECK ((topic_id IS NULL) <> (field_id IS NULL))
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS entry_placement_topic ON entry_placement (topic_id) WHERE topic_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS entry_placement_field ON entry_placement (owner_id, field_id) WHERE field_id IS NOT NULL;

-- Gelesen-Marke je Nutzer und Eintrag mit der gelesenen Version. `read_at` zählt
-- für das Gewicht der Felder (zuletzt geöffnet).
CREATE TABLE IF NOT EXISTS entry_read (
    user_id   BLOB NOT NULL REFERENCES user (id),
    kind      TEXT NOT NULL CHECK (kind IN ('note', 'knowledge')),
    entry_id  BLOB NOT NULL,
    version   INTEGER NOT NULL,
    read_at   INTEGER NOT NULL,
    PRIMARY KEY (user_id, kind, entry_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS entry_read_user_ts ON entry_read (user_id, read_at);

-- Kleine Werte der neuen Oberfläche. `read_baseline`: Was vor diesem Zeitpunkt zuletzt
-- geändert wurde, gilt als gelesen (Bestand vor der Einführung, ADR 0026 Punkt 7).
CREATE TABLE IF NOT EXISTS neu_meta (
    key    TEXT PRIMARY KEY,
    value  INTEGER NOT NULL
) STRICT;
INSERT OR IGNORE INTO neu_meta (key, value)
    VALUES ('read_baseline', CAST(strftime('%s', 'now') AS INTEGER) * 1000);
