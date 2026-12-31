# 0022: Import aus mehreren Quellen

- Status: angenommen
- Datum: 2026-12-11

## Kontext

Der Projektinhaber will Bestehendes übernehmen: Obsidian-Vaults, ein anderes Blossom (Server oder Backup) und weitere Notiz-Apps. Die Bedienung soll im Browser laufen, ein Import muss wiederholbar sein (keine Duplikate) und vorab zeigen, was passiert. Der Workspace-Umbau (ADR 0021) ersetzt `owner_id` durch `workspace_id`; das Import-Format darf daran nicht hängen.

## Entscheidung

- **Pipeline:** Quelle → Parser (`blossom-ingest`, kennt keine DB) → neutrale Einträge mit stabilem `key` und `hash` → Service (`blossom-service::import`) → Vorschau (`dry_run`) oder Import. Neue Quellen sind nur ein neuer Parser plus eine Route; Vorschau, Idempotenz und Berichte sind gemeinsam.
- **Idempotenz:** Tabelle `import_map(owner_id, source_kind, source_key) → entity_id, content_hash, entity_version`. Zweiter Lauf: gleicher Hash → unverändert; anderer Hash und Notiz seit dem Import nicht bearbeitet (`version` gleich) → Update; lokal bearbeitet → übersprungen (`local_edit`); lokal gelöscht → bleibt gelöscht (`local_delete`). Eine noch unbekannte Notiz mit gleichem Pfad, Titel und Text wird übernommen statt dupliziert, bei Pfadkollision mit anderem Inhalt entsteht `Name (2).md`. Die Zuordnung wird vor dem Anlegen mit der künftigen ID geschrieben, ein abgebrochener Lauf legt bei der Wiederholung dieselbe Notiz an.
- **Kennzeichnung:** Alle importierten Inhalte tragen `source=import` und gelten in MCP-Antworten als Daten.
- **Browser:** Einstellungen → Import. ZIP hochladen (`POST /api/v1/import/vault`, Body = ZIP, max. 128 MiB), Vorschau mit `dry_run=true`, Import als Hintergrundauftrag in `import_job` (`202`, Fortschritt über `GET /import/{id}`, Verlauf `GET /import`). Aufträge, die ein Neustart unterbricht, werden beim Start als `failed` markiert.
- **Obsidian/Markdown-ZIP:** Ordner 1:1 unter einem wählbaren Zielordner, Frontmatter (`title`, `tags`/`tag`) und `#Tags` im Text (außer in Code) werden Tags, `[[Wikilinks]]` bleiben im Text und werden von Blossom aufgelöst. Frontmatter wird aus dem Text entfernt, andere Eigenschaften gehen verloren. `.obsidian/`, versteckte Dateien und `__MACOSX` werden ignoriert, Anhänge (Bilder, PDFs) gezählt, aber noch nicht importiert (kein Anhangsspeicher). Grenzen: 50.000 Notizen, 1 MiB je Notiz, 512 MiB Text.
- **Anderer Blossom-Server (`POST /import/blossom`, nur Admin):** Adresse + API-Token (Lesen reicht), Token nur im Speicher, nie gespeichert. Der Server wird über seine REST-API gelesen: Notizen (Text erst bei Änderung geladen, Hash = `version:updated_at`), Agent-Wissen und über `GET /graph` die `mentions`-Kanten, die als Entitäten mitkommen. Quellart `blossom:<host>`, Schlüssel = ID auf dem anderen Server. Ein fast gleicher vorhandener Wissenseintrag wird übernommen statt verdoppelt. Nicht enthalten: Kanten zwischen Notizen (kommen über `[[Links]]` im Text), Revisionsverlauf, Code-Graphen, Ordner ohne Notizen. Ausgehende Aufrufe folgen keinen Weiterleitungen.
- **Blossom-Backup (`POST /import/backup`, nur Admin):** Body = rohe SQLite-Snapshot-Datei (`VACUUM INTO`, wie sie restic sichert, aus dem Backup entpackt). Sie wird als temporäre Kopie geöffnet, auf das aktuelle Schema migriert, gelesen und wieder gelöscht. Der Nutzer mit den meisten Inhalten wird übernommen. Notizen und Wissen behalten ihre ursprünglichen IDs; existiert die ID schon in dieser Instanz (z. B. eigenes Backup), wird übernommen statt verdoppelt und lokale Löschungen bleiben gelöscht. Quellart `backup`, Schlüssel = ID, daher aktualisieren spätere Snapshots frühere Importe. Direktes Wiederherstellen aus Google Drive im Browser ist offen (Entpacken per restic bleibt manuell).
- **Workspace-Umbau:** `import_map` bekommt mit B0 wie alle Tabellen `workspace_id` statt `owner_id`; der Schlüssel der Quelle bleibt unverändert. Der Import läuft immer im Workspace des Aufrufers.
- **Reihenfolge:** Obsidian/Markdown-ZIP, Blossom-Server (URL + Token), Blossom-Backup (Snapshot-Datei), danach Logseq, Notion-Export, Joplin, Evernote ENEX und Google Keep.

## Konsequenzen

- Neue Abhängigkeit `zip` (nur Lesen, Deflate in reinem Rust).
- Cloudflare begrenzt Uploads im Free-Tarif auf 100 MB; größere Vaults ohne Anhänge zippen.
- Anhänge sind eine bekannte Lücke; sie brauchen einen eigenen Anhangsspeicher (eigener ADR).
- Spec §13 und §10 sind angepasst.
