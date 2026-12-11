-- Herkunft importierter Objekte (ADR 0022): macht Importe wiederholbar ohne Duplikate.
-- `source_key` ist die stabile ID in der Quelle (z. B. Vault-Pfad); `content_hash` und
-- `entity_version` erkennen unveränderte Quellen und lokale Änderungen nach dem Import.
CREATE TABLE IF NOT EXISTS import_map (
    owner_id       BLOB NOT NULL REFERENCES user (id),
    source_kind    TEXT NOT NULL,
    source_key     TEXT NOT NULL,
    entity_kind    TEXT NOT NULL CHECK (entity_kind IN ('note', 'knowledge')),
    entity_id      BLOB NOT NULL,
    content_hash   TEXT,
    entity_version INTEGER,
    imported_at    INTEGER NOT NULL,
    PRIMARY KEY (owner_id, source_kind, source_key)
) STRICT;
CREATE INDEX IF NOT EXISTS import_map_entity ON import_map (owner_id, entity_id);
