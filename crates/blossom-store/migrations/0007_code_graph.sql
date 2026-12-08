-- Code-Graphen (ADR 0010): ein Repo als eigene Node im Hauptgraph, Symbole in separaten Tabellen.

CREATE TABLE code_graph (
    id                BLOB PRIMARY KEY,
    owner_id          BLOB NOT NULL REFERENCES user (id),
    name              TEXT NOT NULL,
    repo_url          TEXT,
    built_at_commit   TEXT,
    graphify_version  TEXT,
    entity_id         BLOB REFERENCES entity (id),
    node_count        INTEGER NOT NULL DEFAULT 0,
    edge_count        INTEGER NOT NULL DEFAULT 0,
    version           INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    created_at        INTEGER NOT NULL,
    updated_at        INTEGER NOT NULL,
    deleted_at        INTEGER
) STRICT;

-- Ein Name gehört genau einem lebenden Code-Graph je Besitzer; Löschen gibt ihn frei.
CREATE UNIQUE INDEX code_graph_owner_name ON code_graph (owner_id, name) WHERE deleted_at IS NULL;
CREATE INDEX code_graph_owner_updated ON code_graph (owner_id, updated_at);

CREATE TABLE code_node (
    graph_id         BLOB NOT NULL REFERENCES code_graph (id) ON DELETE CASCADE,
    owner_id         BLOB NOT NULL REFERENCES user (id),
    key              TEXT NOT NULL,
    label            TEXT NOT NULL,
    kind             TEXT NOT NULL,
    source_file      TEXT,
    source_location  TEXT,
    community        INTEGER,
    PRIMARY KEY (graph_id, key)
) STRICT;

CREATE TABLE code_edge (
    graph_id    BLOB NOT NULL REFERENCES code_graph (id) ON DELETE CASCADE,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    src_key     TEXT NOT NULL,
    dst_key     TEXT NOT NULL,
    relation    TEXT NOT NULL,
    confidence  TEXT NOT NULL CHECK (confidence IN ('EXTRACTED', 'INFERRED', 'AMBIGUOUS'))
) STRICT;

CREATE INDEX code_edge_src ON code_edge (graph_id, src_key);
CREATE INDEX code_edge_dst ON code_edge (graph_id, dst_key);

-- Hauptgraph-Kanten um Knotenart `code` erweitern (z. B. `code --about--> entity`).
CREATE TABLE edge_new (
    id          BLOB PRIMARY KEY,
    owner_id    BLOB NOT NULL REFERENCES user (id),
    src_kind    TEXT NOT NULL CHECK (src_kind IN ('note', 'knowledge', 'entity', 'tag', 'code')),
    src_id      BLOB NOT NULL,
    dst_kind    TEXT NOT NULL CHECK (dst_kind IN ('note', 'knowledge', 'entity', 'tag', 'code')),
    dst_id      BLOB NOT NULL,
    relation    TEXT NOT NULL,
    weight      REAL NOT NULL DEFAULT 1.0,
    origin      TEXT NOT NULL CHECK (origin IN ('user', 'agent', 'system', 'llm')),
    created_at  INTEGER NOT NULL,
    UNIQUE (owner_id, src_kind, src_id, dst_kind, dst_id, relation)
) STRICT;
INSERT INTO edge_new SELECT * FROM edge;
DROP TABLE edge;
ALTER TABLE edge_new RENAME TO edge;
CREATE INDEX edge_dst ON edge (dst_kind, dst_id);

-- Revisionen um `code_graph` erweitern.
CREATE TABLE revision_new (
    id           BLOB PRIMARY KEY,
    owner_id     BLOB NOT NULL REFERENCES user (id),
    entity_kind  TEXT NOT NULL CHECK (entity_kind IN ('note', 'knowledge', 'entity', 'folder', 'edge', 'code_graph')),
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
