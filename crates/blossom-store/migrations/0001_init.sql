-- Blossom Schema v1 (Spec §7).
--
-- Konventionen:
--   * IDs sind UUIDv7 als 16-Byte-BLOB (kompakt, Index-freundlich, zeitlich sortiert).
--     Ausnahme: chunk.id ist ein INTEGER-rowid, weil FTS5 und sqlite-vec ihn als Schlüssel nutzen;
--     Chunks sind rein serverintern und werden nie offline erzeugt.
--   * Zeitstempel sind Unix-Millisekunden (INTEGER, UTC).
--   * JSON-Felder sind TEXT.
--   * Jede Tabelle trägt owner_id (Multi-User-Vorbereitung, Autorisierung in blossom-service).
--   * Löschen ist Soft-Delete über deleted_at; version für Optimistic Locking.
--   * chunk_vec (sqlite-vec) folgt in M3, llm_job mit dem Feature llm in M7.

CREATE TABLE user (
    id          BLOB PRIMARY KEY,
    google_sub  TEXT UNIQUE,
    email       TEXT NOT NULL UNIQUE,
    name        TEXT,
    role        TEXT NOT NULL DEFAULT 'user' CHECK (role IN ('admin', 'user')),
    created_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE client (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    name        TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('web', 'android', 'agent')),
    scopes      TEXT NOT NULL DEFAULT '[]',
    created_at  INTEGER NOT NULL,
    last_seen   INTEGER
) STRICT;
CREATE INDEX client_owner ON client (owner_id);

CREATE TABLE note (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    path        TEXT NOT NULL,
    title       TEXT NOT NULL,
    body_md     TEXT NOT NULL DEFAULT '',
    source      TEXT NOT NULL CHECK (source IN ('web', 'android', 'agent', 'import')),
    created_by  BLOB REFERENCES client (id),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    deleted_at  INTEGER,
    version     INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1)
) STRICT;
-- Ein Pfad gehört genau einer lebenden Notiz; gelöschte Notizen geben ihn frei.
CREATE UNIQUE INDEX note_owner_path ON note (owner_id, path) WHERE deleted_at IS NULL;
CREATE INDEX note_owner_updated ON note (owner_id, updated_at);

-- Ordner sind virtuell über note.path; diese Tabelle hält nur leere Ordner.
CREATE TABLE folder (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    path        TEXT NOT NULL,
    created_at  INTEGER NOT NULL,
    UNIQUE (owner_id, path)
) STRICT;

CREATE TABLE knowledge (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    content     TEXT NOT NULL,
    kind        TEXT NOT NULL DEFAULT 'fact'
                CHECK (kind IN ('fact', 'preference', 'reference', 'summary')),
    scope       TEXT,
    confidence  REAL CHECK (confidence IS NULL OR (confidence >= 0 AND confidence <= 1)),
    source_ref  TEXT,
    created_by  BLOB REFERENCES client (id),
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    valid_from  INTEGER,
    valid_to    INTEGER,
    deleted_at  INTEGER,
    version     INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1)
) STRICT;
CREATE INDEX knowledge_owner_updated ON knowledge (owner_id, updated_at);

CREATE TABLE chunk (
    id            INTEGER PRIMARY KEY,
    owner_id      BLOB NOT NULL REFERENCES user (id),
    owner_kind    TEXT NOT NULL CHECK (owner_kind IN ('note', 'knowledge')),
    owner_ref     BLOB NOT NULL,
    idx           INTEGER NOT NULL,
    text          TEXT NOT NULL,
    content_hash  BLOB NOT NULL,
    UNIQUE (owner_kind, owner_ref, idx)
) STRICT;

-- Volltext über chunk.text (External Content, per Trigger synchron).
CREATE VIRTUAL TABLE chunk_fts USING fts5 (
    text,
    content = 'chunk',
    content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER chunk_ai AFTER INSERT ON chunk BEGIN
    INSERT INTO chunk_fts (rowid, text) VALUES (new.id, new.text);
END;
CREATE TRIGGER chunk_ad AFTER DELETE ON chunk BEGIN
    INSERT INTO chunk_fts (chunk_fts, rowid, text) VALUES ('delete', old.id, old.text);
END;
CREATE TRIGGER chunk_au AFTER UPDATE OF text ON chunk BEGIN
    INSERT INTO chunk_fts (chunk_fts, rowid, text) VALUES ('delete', old.id, old.text);
    INSERT INTO chunk_fts (rowid, text) VALUES (new.id, new.text);
END;

CREATE TABLE entity (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    name        TEXT NOT NULL,
    -- normalisierter Name für Entity-Resolution ohne LLM (Spec §8)
    norm_name   TEXT NOT NULL,
    type        TEXT NOT NULL,
    aliases     TEXT NOT NULL DEFAULT '[]',
    summary     TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    deleted_at  INTEGER,
    version     INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1)
) STRICT;
CREATE INDEX entity_owner_norm ON entity (owner_id, norm_name);

CREATE TABLE edge (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    src_kind    TEXT NOT NULL CHECK (src_kind IN ('note', 'knowledge', 'entity', 'tag')),
    src_id      BLOB NOT NULL,
    dst_kind    TEXT NOT NULL CHECK (dst_kind IN ('note', 'knowledge', 'entity', 'tag')),
    dst_id      BLOB NOT NULL,
    relation    TEXT NOT NULL,
    weight      REAL NOT NULL DEFAULT 1.0,
    origin      TEXT NOT NULL CHECK (origin IN ('user', 'agent', 'system', 'llm')),
    created_at  INTEGER NOT NULL,
    UNIQUE (owner_id, src_kind, src_id, dst_kind, dst_id, relation)
) STRICT;
CREATE INDEX edge_dst ON edge (dst_kind, dst_id);

CREATE TABLE tag (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    name        TEXT NOT NULL,
    UNIQUE (owner_id, name)
) STRICT;

CREATE TABLE note_tag (
    owner_id    BLOB NOT NULL REFERENCES user (id),
    note_id     BLOB NOT NULL REFERENCES note (id) ON DELETE CASCADE,
    tag_id      BLOB NOT NULL REFERENCES tag (id) ON DELETE CASCADE,
    PRIMARY KEY (note_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX note_tag_tag ON note_tag (tag_id);

-- OAuth (Spec §11). Codes und Tokens nur als Hash.
-- oauth_client.owner_id ist nullable: DCR/CIMD-Clients registrieren sich, bevor ein Nutzer bekannt ist.
CREATE TABLE oauth_client (
    client_id      TEXT PRIMARY KEY,
    owner_id       BLOB REFERENCES user (id),
    registration   TEXT NOT NULL CHECK (registration IN ('dcr', 'cimd', 'static')),
    name           TEXT NOT NULL,
    redirect_uris  TEXT NOT NULL DEFAULT '[]',
    metadata       TEXT NOT NULL DEFAULT '{}',
    created_at     INTEGER NOT NULL
) STRICT;

CREATE TABLE oauth_code (
    code_hash       BLOB PRIMARY KEY,
    owner_id        BLOB NOT NULL REFERENCES user (id),
    client_id       TEXT NOT NULL REFERENCES oauth_client (client_id) ON DELETE CASCADE,
    redirect_uri    TEXT NOT NULL,
    scopes          TEXT NOT NULL,
    code_challenge  TEXT NOT NULL,
    expires_at      INTEGER NOT NULL,
    used_at         INTEGER
) STRICT;

CREATE TABLE oauth_token (
    token_hash  BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    client_id   TEXT NOT NULL REFERENCES oauth_client (client_id) ON DELETE CASCADE,
    kind        TEXT NOT NULL CHECK (kind IN ('access', 'refresh')),
    scopes      TEXT NOT NULL,
    -- Refresh-Rotation: alle Tokens einer Kette teilen family_id; Wiederverwendung widerruft die Familie.
    family_id   BLOB NOT NULL,
    created_at  INTEGER NOT NULL,
    expires_at  INTEGER NOT NULL,
    revoked_at  INTEGER
) STRICT;
CREATE INDEX oauth_token_family ON oauth_token (family_id);
CREATE INDEX oauth_token_owner_client ON oauth_token (owner_id, client_id);

CREATE TABLE revision (
    id           BLOB PRIMARY KEY,
    owner_id     BLOB NOT NULL REFERENCES user (id),
    entity_kind  TEXT NOT NULL CHECK (entity_kind IN ('note', 'knowledge', 'entity', 'folder', 'edge')),
    entity_id    BLOB NOT NULL,
    version      INTEGER NOT NULL,
    snapshot     TEXT NOT NULL,
    client_id    BLOB REFERENCES client (id),
    ts           INTEGER NOT NULL,
    UNIQUE (entity_kind, entity_id, version)
) STRICT;

CREATE TABLE audit (
    seq        INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_id   BLOB NOT NULL REFERENCES user (id),
    client_id  BLOB REFERENCES client (id),
    action     TEXT NOT NULL,
    target     TEXT NOT NULL,
    ts         INTEGER NOT NULL
) STRICT;
CREATE INDEX audit_owner_ts ON audit (owner_id, ts);

CREATE TABLE import_job (
    id           BLOB PRIMARY KEY,
    owner_id     BLOB NOT NULL REFERENCES user (id),
    source_kind  TEXT NOT NULL,
    status       TEXT NOT NULL DEFAULT 'queued'
                 CHECK (status IN ('queued', 'running', 'done', 'failed')),
    stats        TEXT NOT NULL DEFAULT '{}',
    error        TEXT,
    created_at   INTEGER NOT NULL,
    finished_at  INTEGER
) STRICT;
