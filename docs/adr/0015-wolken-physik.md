# 0015: Wolken-Physik für Themen-Anordnung

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Bisher lagen die Themen-Wolken fest auf einem Ring (bis `graph.topics.ring_max`) oder auf einer Fibonacci-Kugel um die Mitte (ADR 0008, 0014). Die Reihenfolge auf dem Ring bzw. der Kugel hing nur von der Cluster-ID ab, nicht von den tatsächlichen Verbindungen zwischen den Themen. Stark vernetzte Themen lagen dadurch oft auf gegenüberliegenden Seiten, während unverbundene Themen nebeneinander standen.

## Entscheidung

- **Wolkengraph vor der Knoten-Simulation:** Der Web Worker berechnet vor der Knoten-Simulation eine eigene, kleine 3D-Kräftesimulation über die Themen-Wolken (`cloudLayout` in `web/src/graph/cloudLayout.ts` mit `d3-force-3d`). Kanten zwischen verschiedenen Clustern (inklusive Kanten zum Root-Knoten, sofern eine Root-Wolke existiert) werden je Wolkenpaar aufsummiert und durch `√(Größe A · Größe B)` normiert, damit große Wolken nicht allein durch ihre Knotenanzahl dominieren.
- **Deterministische Kräftesimulation:** Start auf einer deterministischen Fibonacci-Kugel mit Abstoßung (`forceManyBody`, Stärke relativ zur Wolkengröße), Federkraft (`forceLink`, Soll-Abstand `(r_a + r_b) · spacing`, Stärke aus normiertem Gewicht · `attraction`), sanfter Zentrierung, Kollision (`forceCollide` + Nach-Relaxation für Mindestabstand `(r_a + r_b) · RING_OVERLAP_FACTOR · spacing`), fester Root-Wolke im Ursprung (`fx/fy/fz = 0`, übrige Wolken halten `CENTER_CLEARANCE_FACTOR` Abstand) sowie anschließender Streckung über `stretch_x`/`stretch_y`. Das Ergebnis liefert die Ankerpunkte für die unveränderte Knoten-Simulation.
- **Abschaltbar und steuerbar über Katalog-Einstellungen (`graph.topics`):**
  - `graph.topics.layout` (`connections` | `ring`, Standard `connections`),
  - `graph.topics.attraction` (`0.0` bis `3.0`, Standard `1.0`),
  - `graph.topics.repulsion` (`0.0` bis `5.0`, Standard `1.0`),
  - `graph.topics.iterations` (`50` bis `1000`, Standard `300`).
- **Rückfall auf Ring:** `layout = "ring"`, weniger als 3 Wolken oder keine Querverbindungen zwischen Wolken nutzen exakt die bisherige `ringAnchors`-Berechnung.

## Konsequenzen

- Inhaltlich verbundene Themen-Wolken rücken sichtbar zusammen, unverbundene halten Abstand; die Root- bzw. Besitzer-Wolke bleibt fest in der Mitte.
- Die zusätzliche Simulation läuft einmalig im Web Worker auf 5–50 Wolken (wenige zehn Millisekunden, keine neuen Abhängigkeiten, kein Aufwand pro Frame).
- Über `graph.topics.layout = "ring"` bleibt die bisherige Darstellung unverändert erreichbar.
- Spec §14 angepasst.
