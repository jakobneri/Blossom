# 0013: Gültigkeit, Ablösung und verwandte Fakten

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Agent-Wissen (`knowledge`) trägt bereits die Felder `valid_from` und `valid_to`, bisher wurden diese aber bei `recall`, `search`, im Dubletten-Schutz (`find_duplicate_knowledge`) und im Graph nicht ausgewertet. Veraltete oder zeitlich begrenzte Fakten blieben dadurch in der Suche und im Kontext-Einstieg sichtbar und konnten sogar das Anlegen neuer Fakten als Dublette blockieren. Gleichzeitig fehlten ein atomarer Weg, einen überholten Fakt abzulösen (`supersedes`), sowie ein Hinweis auf thematisch nahe, bereits gespeicherte Fakten beim Anlegen (`related`).

## Entscheidung

1. **Einheitliche Gültigkeitsregel:** Ein Wissenseintrag ist gültig genau dann, wenn `deleted_at IS NULL AND (valid_from IS NULL OR valid_from <= now) AND (valid_to IS NULL OR valid_to > now)`.
   - `recall` liefert nur noch gültiges Agent-Wissen (Filterung in SQL).
   - `search` schließt nicht-gültige Einträge standardmäßig in SQL aus. Ein optionaler Parameter `include_expired: bool` (Standard `false`, in Service `SearchQuery`, REST `GET /search` und MCP `search`) erlaubt das Einbeziehen abgelaufener Einträge; diese tragen dann `expired: true`.
   - `find_duplicate_knowledge` vergleicht ausschließlich gegen gültige Einträge.
   - `/graph` (und Nachbarschaft) behält abgelaufene Wissenseinträge sichtbar und markiert sie mit `expired: true`, damit die Webapp sie gedimmt darstellen kann.

2. **Ablösung (`supersedes`):** `add_knowledge` (`NewKnowledge`, `POST /api/v1/knowledge`, MCP `add_knowledge`) erhält optional `supersedes: Option<Id>`.
   - Ist `supersedes` gesetzt, läuft alles in **einer** SQLite-Transaktion: neuer Eintrag wird angelegt (Revision + Audit), alter Eintrag erhält `valid_to = now`, erhöht `version` und schreibt Revision + Audit, und eine Kante `REL_SUPERSEDES` (`"supersedes"`, neu → alt) wird mit `origin` (`agent` oder `user` je nach Akteur) gespeichert.
   - Fehlt der alte Eintrag, ist gelöscht oder gehört einem anderen Besitzer → `404`; ist er bereits abgelaufen → `409 Conflict` (es wird nichts angelegt).
   - In der Graph-Analyse (ADR 0009, `graph_analysis.rs`) zählt `supersedes` als `stated`; `affected` und `shortest_path` behandeln sie wie andere explizite Kanten.
   - `GET /api/v1/knowledge/{id}` und `get_entity` (`GET /api/v1/entities/{id}`) ergänzen auf betroffenen Einträgen `superseded_by` (ID + kurze Textvorschau) bzw. `supersedes` (ID + kurze Textvorschau).

3. **Verwandte Fakten (`related`):** Findet `add_knowledge` keine Dublette, sucht der Service nach gültigen Einträgen, die mindestens eine übergebene Entität teilen und deren Kosinus-Ähnlichkeit im Bereich `[embed.related_threshold, embed.duplicate_threshold)` liegt (`related_threshold` Standard `0.8`). Ohne Embedding-Modell greift ein Fallback über gemeinsame übergebene Entitäten und FTS-Begriffe. Maximal 3 Treffer.
   - Der neue Eintrag wird dennoch gespeichert; `AddedKnowledge` liefert `related: [{id, content, similarity, shared_entities}]` und bei nicht-leerem `related` zusätzlich `hint` mit dem Verweis auf `update_knowledge(id, {valid_to})` oder `supersedes`.
   - Die Laufzeit wird per `record_since` (Metrik `"related"`) erfasst.

4. **Pflege-Oberfläche (Webapp, Folge-PR):** Abgelaufene Wissenseinträge werden im 3D-Graph gedimmt und über eine eigene Wartungsansicht (`/maintenance`) gepflegt.

## Konsequenzen

- Keine Datenbank-Migration nötig: bestehende Spalten `valid_from`/`valid_to`, `edge` und `revision` genügen.
- Neuer Konfigurationsschlüssel `embed.related_threshold` (Standard `0.8`).
- Spec: §7, §8, §9, §10 und §14 angepasst.
