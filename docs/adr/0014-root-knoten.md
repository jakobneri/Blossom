# 0014: Root-Knoten im Graph einstellbar

- Status: angenommen
- Datum: 2026-12-08

## Kontext

ADR 0007 und 0008 legen das Thema des Besitzers in die Mitte. Hängt „Jakob“ als Entität an vielen Einträgen, ist er ein Hub: Louvain zieht ihn in das größte Thema (Blossom), das dann die Mitte beansprucht und ihn verschluckt.

## Entscheidung

- Neue Einstellung `graph.topics.root` (Text, Standard leer): Name der Entität, die fest im Zentrum liegt. Leer = die Entität mit dem Namen des Besitzers (voller Name, Vorname oder E-Mail-Teil, wie in ADR 0008).
- `/graph` liefert `root` (Knoten-ID), wenn eine passende Entität im Graph ist. Der Root-Knoten nimmt am Clustering nicht teil: Er gehört zu keinem Thema und benennt keines.
- Einträge, die den Root-Knoten per `mentions` erwähnen (Persönliches), bilden mit ihm eine eigene Wolke („Jakob“, `center: true`) in der Mitte und nehmen nicht an den Themen teil. Projektwissen hängt an Themen-Entitäten, nicht am Root.
- Der Layout-Worker fixiert den Root-Knoten im Ursprung, Kanten zu ihm ziehen kaum, die Themen ordnen sich mit Mindestabstand im Ring oder auf der Kugel darum.
- Ohne passende Entität gilt das Verhalten aus ADR 0008 (Besitzer-Thema `center`).
- Setzbar über Einstellungsseite (Auswahl aus vorhandenen Entitäten), `blossom.toml` und MCP `update_settings`.

## Konsequenzen

- Die Entität mit dem Besitzernamen ist standardmäßig Root; wer das nicht will, setzt einen anderen Namen.
- Wirkt nach dem Neuladen des Graphs.
