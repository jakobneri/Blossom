# Graph-Performance: Messung und Maßnahmen

Stand 2026-12-10. Messung: `web/tests/perf-graph.spec.ts` (Opt-in, siehe Kopfkommentar). Synthetischer Code-Graph mit N Knoten und etwa 1,5 N Kanten, Chromium headless mit Software-Rasterizer (SwiftShader), 1280x800, 90 Mausbewegungen mit gedrückter Taste (Orbit). Das Skript liest über den Haken `__perf` am `.graph-canvas` den Render-Zähler und die Profiler-Samples der Szene.

**Wichtig:** SwiftShader ist langsamer als jede echte GPU. Absolute Zahlen sind nicht auf Pi 5 oder Handy übertragbar, die Verhältnisse zwischen Vorher und Nachher aber schon (Füllrate und Fragment-Arbeit dominieren).

## Befund

- Die CPU-Seite (JS pro Frame: Controls, Billboards, Render-Submit) ist klein: p95 etwa 2 bis 3 ms bis 5.000 Knoten. Hover-Raycast bei 8.000 Knoten: 2 ms.
- Der Frame-Abstand wächst dagegen deutlich mit der Knotenzahl: Rasterisierung, nicht JavaScript, ist der Engpass. Ein CPU-Profil zeigt bei 8.000 Knoten fast die ganze Zeit in `(program)` (nativ), JS nur etwa 100 ms.
- Größter Einzelposten ist Multisample-Antialiasing: ohne MSAA fällt der Frame-Abstand bei 3.000 Knoten von 533 auf 300 ms. Wolken-Puffs (bereits auf 1.500 gedeckelt) kosten dagegen kaum etwas (300 gegen 283 ms ohne Puffs).
- Idle: Die Szene rendert nur bei Änderung (Kamera, Layout, Hover, Auswahl). Im Stillstand 0 Frames in 2 s (Test `idle graph renders no frames after layout settled`).

## Maßnahmen

- Antialiasing aus bei mehr als 2.000 Knoten oder `devicePixelRatio >= 2` (dort fällt es kaum auf).
- Pixeldichte höchstens 1,5 bei Touch-Geräten (`pointer: coarse`) oder mehr als 3.000 Knoten, sonst höchstens 2.
- Messhaken `__perf` und Idle-Test, damit spätere Änderungen messbar bleiben.

## Ergebnis (Frame-Abstand p95, Orbit)

| Knoten | vorher | nachher | Änderung |
|---:|---:|---:|---:|
| 1.000 | 283 ms | 317 ms (unverändert, AA bleibt an, Messrauschen) | ±0 |
| 3.000 | 533 ms | 300 ms | -44 % |
| 5.000 | 883 ms | 417 ms | -53 % |

JS-Zeit pro Frame (p95) bleibt bei 2,5 bis 3 ms. Idle: 0 Frames.

## Offen

- Bei 10.000 und mehr Knoten bleibt der Software-Rasterizer so langsam, dass Playwright-Mausbewegungen in Timeouts laufen; Messung dort nur mit echter GPU sinnvoll.
- Kanten-Ausdünnung und Cluster-LOD für >20.000 Knoten (Graph lädt bis 20k, Server bis 50k): erst bei Messung auf echter Hardware entscheiden.
