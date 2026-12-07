# 0006: Themen-Cluster per Louvain statt Label Propagation

- Status: angenommen
- Datum: 2026-12-07

## Kontext

Die Themen-Cluster im Graph (ADR 0005) entstanden per Label Propagation über die `similar`-Kanten. Auf dem Pi mit echten Daten (rund 30 Notizen, e5-Modell) landete alles in einem Thema. e5 liefert für fast alle Texte Ähnlichkeiten zwischen 0,75 und 0,9, mit Top-5 je Objekt ist der `similar`-Graph dicht und fast gleich gewichtet. Label Propagation läuft auf solchen Graphen zu einer einzigen Gemeinschaft zusammen. Entitäten und Tags haben keine `similar`-Kanten und blieben ohne Thema.

## Entscheidung

- Die Gewichte werden je Graph auf 0..1 gespreizt (`0,05 + x²`, x relativ zu Minimum und Maximum der Abfrage). So zählt der Unterschied zwischen „etwas ähnlicher“ und „weniger ähnlich“.
- Gemeinschaften per Louvain (Modularität, gewichtet, deterministische Reihenfolge, mehrere Ebenen). Mindestgröße bleibt 3.
- Knoten ohne Thema (Entitäten, Tags, Notizen ohne Embedding) übernehmen in einer Runde das häufigste Thema ihrer direkten Nachbarn über die übrigen Kanten.

## Konsequenzen

- Themen trennen sich auch bei dichten, gleichförmigen Ähnlichkeiten. Kosten bleiben bei 5.000 Knoten im Millisekundenbereich, ohne Modell zur Abfragezeit.
- Die Spreizung ist relativ: Wie fein die Themen werden, hängt von der Abfrage ab (Filter ändern die Themen leicht).
- Spec §14 angepasst.
