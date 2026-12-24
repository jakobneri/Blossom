-- Business B4 (ADR 0021, Spec §5): Herkunft von Einträgen, die ein Nutzer aus einem Workspace
-- in einen anderen geteilt hat. Nur hinzufügend. Kopie und Original sind danach unabhängig.
CREATE TABLE IF NOT EXISTS share_link (
    id             BLOB PRIMARY KEY,
    src_workspace  BLOB NOT NULL REFERENCES workspace (id),
    src_kind       TEXT NOT NULL CHECK (src_kind IN ('note', 'knowledge')),
    src_id         BLOB NOT NULL,
    dst_workspace  BLOB NOT NULL REFERENCES workspace (id),
    dst_id         BLOB NOT NULL,
    mode           TEXT NOT NULL CHECK (mode IN ('copy', 'move')),
    by_user        BLOB NOT NULL REFERENCES user (id),
    ts             INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS share_link_dst ON share_link (dst_workspace, dst_id);
CREATE INDEX IF NOT EXISTS share_link_src ON share_link (src_workspace, src_id);
