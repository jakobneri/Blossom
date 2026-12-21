-- Business B3a (ADR 0021): `owner_id` der Inhaltstabellen ist die Workspace-ID und darf damit
-- auch auf einen Team-Workspace zeigen. Der Fremdschlüssel wechselt von `user` auf `workspace`.
--
-- Nur der Text der Fremdschlüssel-Klausel ändert sich, keine Zeile und keine Spalte
-- (SQLite-Doku, ALTER TABLE, Abschnitt „Making Other Kinds Of Table Schema Changes“,
-- Variante mit `writable_schema` für Änderungen, die den Inhalt nicht berühren).
-- Tabellen, die zu einem Nutzer gehören (client, oauth_*, web_session, user_settings,
-- credential), behalten ihren Fremdschlüssel auf `user`.

PRAGMA writable_schema = ON;

UPDATE sqlite_schema
SET sql = replace(sql, 'REFERENCES user (id)', 'REFERENCES workspace (id)')
WHERE type = 'table'
  AND name IN (
      'note', 'folder', 'knowledge', 'chunk', 'entity', 'edge', 'tag', 'note_tag',
      'revision', 'audit', 'import_job', 'import_map',
      'code_graph', 'code_node', 'code_edge'
  )
  AND sql LIKE '%REFERENCES user (id)%';

PRAGMA schema_version = 1000000;  -- erzwingt ein Neuladen des Schemas in allen Verbindungen
PRAGMA writable_schema = OFF;
