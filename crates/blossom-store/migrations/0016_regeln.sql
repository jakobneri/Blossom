-- ADR 0026 Punkt 4: feste Regeln („alles mit ‚Zelt‘ in dieses Thema“). Nur hinzufügend.
CREATE TABLE IF NOT EXISTS placement_rule (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES workspace (id),
    words       TEXT NOT NULL,
    field_id    TEXT NOT NULL,
    topic_id    BLOB REFERENCES entity (id),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    deleted_at  INTEGER,
    version     INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1)
) STRICT;
CREATE INDEX IF NOT EXISTS placement_rule_owner ON placement_rule (owner_id) WHERE deleted_at IS NULL;
