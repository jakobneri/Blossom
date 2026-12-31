# 0005: Statistik und Embedding-Funktionen (M4.5)

- Status: angenommen
- Datum: 2026-12-07

## Kontext

Der Projektinhaber will sehen, wie gut Blossom im Alltag funktioniert: Antwortzeiten, Suchen, Embedding-Nutzung, welcher Agent was tut. Ob sich die Embeddings (ADR 0004) lohnen, soll sich an echten Daten zeigen. Außerdem sollen die Embeddings mehr leisten als Suche und „ähnlich“-Kanten. Beides kommt vor Android (M5), damit die App die Statistik gleich mit anzeigen kann.

## Entscheidung

**Statistik**

- Messpunkte: jede HTTP-Anfrage (Route-Vorlage, Status, Dauer, Client), jeder MCP-Tool-Aufruf (Toolname, Fehler, Dauer, Client), jede Suche (Suchtext, Länge, Trefferzahl, Treffer nur aus Vektoren, Dauer), Embedding-Ereignisse (Laden mit Dauer und RSS, Entladen mit RSS, Batches mit Abschnitten und Dauer).
- Speicherung lokal in SQLite, nichts verlässt den Server. Rohdaten 30 Tage (`metrics.retention_days`), danach nur Tageswerte (Anzahl, Fehler, Summe und Maximum der Dauer).
- Suchtexte werden gespeichert (Projektinhaber, 2026-12-07), abschaltbar mit `metrics.store_queries = false`.
- Schreiben gepuffert: Ereignisse sammeln sich im Speicher und gehen gebündelt in die Datenbank (spätestens nach 5 s oder 256 Ereignissen). Ein Timer läuft nur, solange der Puffer nicht leer ist; im Leerlauf keine Aktivität. Aufräumen und Verdichten beim Schreiben, höchstens einmal pro Stunde.
- Auswertung `GET /api/v1/stats?days=1|7|30` (Scope `admin`): Kennzahlen, Perzentile je Endpoint und Tool, Zeitreihen, Suchen, Embeddings, Clients, Wachstum. Webseite „Statistik“, später dieselbe API in Android.
- Abschaltbar mit `metrics.enabled = false`.

**Embedding-Funktionen**, jeweils nur mit geladenem Modell, sonst entfällt die Funktion still:

- Dubletten-Schutz: `add_knowledge` meldet einen fast gleichen vorhandenen Eintrag zurück, statt einen zweiten anzulegen. Gleicher Text (ohne Groß-/Kleinschreibung und Satzzeichen) wird auch ohne Modell erkannt; mit Modell zählt Kosinus-Ähnlichkeit ab `embed.duplicate_threshold` (Standard 0,95, auf dem Pi mit e5 prüfen). `allow_duplicate` legt trotzdem an. Die Statistik zählt Prüfungen und verhinderte Dubletten.
- Vorschläge für Tags, Ordner und Links einer Notiz aus ihren nächsten Nachbarn.
- Themen-Cluster im Graph aus den `similar`-Kanten (ohne Modell zur Abfragezeit).
- MCP-Tool `recall(context)`: kompakte, passende Notizen und Fakten zum aktuellen Gesprächsthema.

Abgelehnt: Inhalte nur als Embedding zu speichern. Ein Embedding ist verlustbehaftet; der Text bleibt die Quelle, das Embedding der Index.

## Konsequenzen

- Neue Tabellen `metric` und `metric_daily`, Migration in `blossom-store`. Pro Anfrage ein paar Mikrosekunden für das Puffern; Schreiblast gebündelt.
- Spec: §6 (Budget gilt mit Statistik), §7 (Tabellen), §9 (`recall`), §10 (`/stats`, Vorschläge), §14 (Seite Statistik), §16 (Monitoring), §17 (M4.5).
