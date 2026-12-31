# 0017: Verschachtelte Themen (Oberthemen und Unterthemen)

- Status: angenommen
- Datum: 2026-12-10

## Kontext

Der Graph zeigt eine flache Ebene von Themen-Wolken (ADR 0006, 0008, 0014). Der Projektinhaber will große Wolken (z. B. „Gaming“), die beim Hineinzoomen in kleinere Themen („Minecraft“, „Star Citizen“) zerfallen. Themen werden bei jeder `/graph`-Abfrage berechnet (Louvain, nichts gespeichert); der Root-Knoten (ADR 0014) und die Wolken-Physik (ADR 0015) bleiben unverändert. Ein anderer Thread arbeitet an der Graph-Performance; diese ADR ändert nur die Themen-Zuordnung und fügt Felder an, kein neues Rendering-Verfahren.

## Entscheidung

**Hierarchie hybrid: Agent kann sie festlegen, sonst wird sie abgeleitet.**

1. **Explizit:** Neue Relation `part_of` zwischen zwei Entitäten („Minecraft“ `part_of` „Gaming“), gesetzt über das bestehende MCP-Tool `link` (kein neues Tool) oder die Webapp. Sie hat Vorrang. Zyklen werden beim Schreiben abgelehnt, höchstens ein Oberthema je Entität, Tiefe höchstens 3.
2. **Abgeleitet:** Louvain liefert bereits mehrere Ebenen (ADR 0006). Die Ebene mit den wenigsten Gemeinschaften (jeweils ≥ 3 Mitglieder) wird `level 0`, jede Verfeinerung darunter eine Ebene tiefer. Ein abgeleitetes Oberthema entsteht nur, wenn es mindestens zwei Unterthemen mit je ≥ 3 Mitgliedern hat. Sonst bleibt es flach.
3. **Zusammenspiel:** Hat eine Themen-Entität `part_of`-Kanten, bildet sie ihr Unterthema im Oberthema ihres Ziels; abgeleitete Zuordnung füllt nur Lücken. Ein Thema, das der Agent explizit einsortiert hat, wird nie automatisch verschoben.
4. **Benennung:** wie ADR 0008. Ein Oberthema heißt nach seiner `part_of`-Ziel-Entität, sonst nach der häufigsten Entität über alle Mitglieder aller Unterthemen.
5. **Root:** unverändert nicht Teil der Hierarchie (ADR 0014).

**API (`GET /graph`):** `topics[]` bekommt `parent` (Themen-ID oder `null`), `level` (0 = Wurzel) und `children_count`. Jeder Knoten behält `cluster` (das Wurzel-Thema, kompatibel zu heute) und bekommt `topic_path` (Indizes von oben nach unten, nur bei Unterthemen). Der Parameter `topic_depth` (1 bis 3) begrenzt die Tiefe; **Standard 1 = flach wie bisher**, bis die Zoom-UI fertig ist, die `topic_depth=3` anfordert. Die explizite Hierarchie fasst Wolken dann schon bei Tiefe 1 zum Oberthema zusammen. Der Server filtert und nummeriert `clusters` für die gewählte Tiefe neu.

**MCP:** `link(src, dst, "part_of")` genügt; die Tool-Beschreibung nennt `part_of` als Weg für Oberthemen („Minecraft part_of Gaming“) und rät, nur Themen-Entitäten zu verbinden, nie Personen oder den Root. `get_entity` zeigt `part_of` in `relations` (Richtung `out` = Oberthema, `in` = Unterthemen). `graph_insights` und `explain_node` melden Themen mit Pfad („Gaming › Minecraft“). Keine weiteren Tools; die Agent-Löschwerkzeuge (Entitäten löschen) sind ein eigener Punkt.

**Semantic Zoom (Webapp/Android-WebView):**
- Die Kamera-Distanz zum Schwerpunkt der Wolke entscheidet über die sichtbare Ebene. Weit weg: nur Level-0-Wolken mit Pill-Label und die Hubs der Knoten; Knoten kleiner Unterthemen sind gebündelt (ein halbtransparenter Platzhalter je Unterthema, keine Einzelknoten).
- Nähert sich die Kamera einem Oberthema unter eine Schwelle (Verhältnis Distanz zu Wolkenradius, mit Hysterese ≈ 15 %), blendet das Oberthema-Label aus und die Unterthemen-Wolken samt ihrer Labels weich ein (Opazität über ca. 300 ms, keine Neuberechnung des Layouts).
- Layout: Das Kräfte-Layout (ADR 0015) bekommt Unterthemen als Anker im Radius ihres Oberthemas; der Worker rechnet einmal pro Datenstand, Zoomen ändert nur Sichtbarkeit und Materialien.
- Antippen eines Knotens zoomt auf ihn und aktiviert die Ebene seines tiefsten Themas.
- Performance: sichtbare Einzelknoten pro Ebene begrenzt (LOD), Knoten ferner Wolken werden nicht gezeichnet; das stützt das Ziel 5.000 Nodes und widerspricht der Performance-Arbeit nicht.
- Keine neuen Bedienelemente (ADR 0007 bleibt: keine Filter, keine Legende).

## Konsequenzen

- Keine Migration: `part_of` ist eine normale Kante (`relation:part_of`, `origin=agent|user`). Es werden keine Themen gespeichert, also gibt es keinen Pflegeaufwand und nichts, was verwaisen kann.
- Abgeleitete Hierarchie schwankt wie die Themen selbst (ADR 0006); wer Stabilität will, setzt `part_of`.
- Entschieden (Projektinhaber, 2026-12-10): `part_of` setzen zunächst nur Agenten, nicht die Webapp.
- `link` mit `part_of` ersetzt ein vorhandenes Oberthema derselben Entität und lehnt Zyklen sowie Nicht-Entitäten ab.
- Umsetzung: Backend (`graphview.rs`, Validierung in `link`, MCP-Texte, Tests), danach Zoom-UI per Gemini-Prompt. Spec §14, §9, §10 beim Umsetzen anpassen.

## Nachtrag (2026-12-10): automatische Oberthemen

Der Projektinhaber will keine festen Listen: Ähnliche Themen sollen sich selbst unter ein Oberthema stellen. Nach den expliziten und den abgeleiteten Unterthemen läuft ein zweiter Louvain-Lauf über den Themen-Graph (Kantensumme zwischen zwei Wurzel-Themen, `similar` mit Faktor 0,15, normiert durch √(Größe·Größe)). Gruppen mit mindestens 2 Themen und höchstens der Hälfte aller Wurzel-Themen werden zu einem neuen Oberthema. Der Root-Cluster und Themen mit tieferem Unterbau bleiben außen vor. Name vorläufig nach den zwei größten Kindern („Netzwerk · Microsoft 365“); ein Agent vergibt einen schöneren Namen per `part_of` auf eine benannte Entität (Projektinhaber, 2026-12-10).

## Nachtrag (2026-12-10): Hauptgruppen per Wortliste

Damit der Agent weniger zu tun hat, gibt es die Einstellung `graph.topics.groups` (kommagetrennte Ein-Wort-Gruppen, z. B. „Arbeit, Projekte, Gaming, Privat“; Standard leer). Ist sie gesetzt, ersetzt sie die automatische Gruppierung nach Verbindungen: Jedes Wurzel-Thema ohne Oberthema wird dem semantisch nächsten Wort zugeordnet (Embedding des Themennamens gegen das Wort, Kosinus ≥ 0,8 und Abstand zum zweitbesten ≥ 0,015, sonst bleibt es einzeln). Existiert schon ein Wurzel-Thema mit dem Namen des Worts (z. B. per `part_of`), wird es zum Oberthema, sonst entsteht eins ab zwei Mitgliedern. `part_of` vom Agenten hat Vorrang. Die Zuordnung wird je (Name, Wortliste) im Speicher gemerkt, das Modell lädt also nur für neue Themennamen und wird wie sonst nach Leerlauf entladen. Ohne Modell bleibt es bei `part_of`.
