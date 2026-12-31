# 0012: Einstellungs-Datei für Darstellung und Verhalten

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Der Projektinhaber will Blossom bis ins Detail selbst anpassen: Graph-Physik (Schwerkraft, Elastizität, Abstoßung, Dämpfung), Farben, Schriften, Knotenformen, Wolken, Labels, Bedienung (#77). Die Werte stecken bisher als Konstanten im Web-Code (`web/src/graph/nebula.ts`, `layout.worker.ts`, `Scene.tsx`, `index.css`). Anforderungen: eine für den User sichtbare und editierbare Datei als einzige Quelle; die Einstellungsseite schreibt in diese Datei; Agenten können sie per MCP für den User ändern. Leitplanken: ein Binary, keine Polling-Loops, Logik im Service, Revision und Audit bei Agenten-Schreibzugriffen, Multi-User-vorbereitet.

## Entscheidung

1. **Format TOML.** Lesbar, Kommentare möglich, gleich wie `config.toml`. Geändert wird mit `toml_edit`, damit Kommentare, Reihenfolge und Formatierung des Users erhalten bleiben, wenn Seite oder Agent einzelne Werte setzen.
2. **Die Datei ist sparsam:** Sie enthält nur Werte, die vom Standard abweichen. Standardwerte stehen im Code. Ein neuer, leerer Stand hat nur einen Kopfkommentar.
3. **Ort: pro Besitzer in der Datenbank** (`user_settings`: owner_id, body, version, updated_at), nicht als Datei auf dem Server-Dateisystem. Gründe: Multi-User (`owner_id`), Backup über den bestehenden SQLite-Snapshot, Revisionen/Audit, Zugriff für Agenten von überall. „Sichtbar für den User“ heißt: die Einstellungsseite zeigt die Datei als Rohtext (bearbeitbar, herunterladbar), REST und MCP liefern sie wörtlich.
4. **Katalog als einzige Quelle für Schlüssel** (`crates/blossom-service/src/settings/catalog.rs`): Schlüssel, Art (`number`, `integer`, `bool`, `color`, `palette`, `choice`, `text`), Standard, Grenzen, Schrittweite, Beschriftung und Erklärung. Daraus kommen Validierung, `GET /settings/schema`, die MCP-Beschreibung und die generisch gebaute Einstellungsseite. Neue Einstellung = neue Zeile im Katalog (+ Anbindung im Client).
5. **Validierung streng beim Schreiben, nachsichtig beim Lesen.** Unbekannte Schlüssel, falsche Typen und Werte außerhalb der Grenzen → 422 mit Liste aller Probleme. Steht in einer gespeicherten Datei etwas Ungültiges (z. B. ein später entfernter Schlüssel), gilt dafür der Standard und `warnings` nennt es; Blossom bricht nie wegen der Datei. Grenzen schützen auch vor Leistungsfallen (z. B. `graph.clouds.max_puffs` ≤ 5.000). Datei max. 64 KiB.
6. **Schreibwege:** `PATCH /api/v1/settings` mit `set` (Schlüssel → Wert), `reset` (Schlüssel, Sektion oder `*`) oder `toml` (ganze Datei ersetzen). Optimistic Locking über `version` (409). Jede Änderung schreibt eine `revision` (`entity_kind = settings`, `entity_id = owner_id`) und einen Audit-Eintrag `settings.update`.
7. **MCP:** `get_settings(schema?)` und `update_settings(set?, reset?, toml?, version?)`. Scopes wie Notizen: lesen `notes:read`, schreiben `notes:write`, damit bestehende Agenten-Tokens ohne neue Zustimmung funktionieren.
8. **Pro User, keine globalen Overrides und keine Werte pro Gerät** (vorerst). Handy und Desktop nutzen dieselbe Datei. Spätere Erweiterung möglich (z. B. Sektion `[mobile]`), dann eigenes ADR.
9. **Live-Reload ohne Polling:** Die Einstellungsseite wendet Änderungen sofort lokal an (Vorschau) und speichert entprellt. Andere offene Tabs und die Android-WebView holen `GET /settings` beim Start, bei `focus`/`visibilitychange` und nach dem Speichern neu und übernehmen die Werte, wenn sich `version` geändert hat. Physik-Werte wirken beim nächsten Layout-Lauf (Neu laden). SSE (`/events`) kann das später ersetzen.
10. **Aufteilung:** Server-Grundlage (Katalog, Speicherung, REST, MCP) in diesem ADR. Einstellungsseite und Anbindung von Graph und Oberfläche in der Webapp folgen (Prompt für Gemini: `/mnt/project-files/reviews/settings/gemini-prompt-einstellungen.md`). Die Android-App übernimmt `ui.colors` für ihre nativen Screens; Graph und Statistik bekommt sie über die WebView automatisch.

## Konsequenzen

- Alle bisher fest verdrahteten Darstellungswerte ziehen in den Katalog; der Web-Code liest sie aus `values` statt aus Konstanten. Standardwerte entsprechen exakt dem bisherigen Aussehen.
- Neue Abhängigkeit `toml_edit` (ohne Default-Features, teilt den Parser mit `toml`).
- Revisionen der Datei sind gespeichert; eine Wiederherstellen-Oberfläche kann später kommen.
- Spec: §7 (`user_settings`), §9 (Tools), §10 (Endpunkte), §14 (Einstellungsseite), §15 (Android), §17 (Roadmap).
