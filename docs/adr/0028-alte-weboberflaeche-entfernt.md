# ADR 0028: Alte Weboberfläche entfernt

Status: angenommen

## Kontext

Seit dem Umstieg (Server 0.6.0) ist die Oberfläche unter `/neu` der Standard. Die frühere Webapp (Ordner, Notizen, 3D-Graph, Statistik, Pflege, Einstellungen) blieb unter `/f/` und über `ui.neu_enabled = false` als Rückweg erreichbar. Die Android-App 0.8.0 zeigt die neue Oberfläche nativ.

## Entscheidung

- Der Code der alten Oberfläche (Ansichten, Seitenleiste, Editor, 3D-Graph, Dateibaum, Einbettung für die Android-WebView) entfällt, ebenso die Abhängigkeiten three.js, 3d-force-graph, d3-force-3d, CodeMirror und Tabler Icons.
- `web/index.html` bleibt als kleine Seite für Anmeldung und Einrichtung (ADR 0020); angemeldete Nutzer leitet sie auf `/neu` weiter.
- Die Einstellung `ui.neu_enabled` entfällt. Ein übrig gebliebener Eintrag in `blossom.toml` wird als unbekannter Schlüssel gemeldet und sonst ignoriert.
- Rückweg bei Problemen: Snapshot und älteres Image (`deploy/README.md`), nicht mehr ein Schalter.

## Folgen

- Android-Apps vor 0.8.0 laden Graph, Statistik und Code als WebView auf `/graph`, `/stats` und `/code/…`. Diese Seiten gibt es nicht mehr; die Apps müssen auf 0.8.0 oder neuer aktualisiert werden.
- Die Web-Oberfläche kennt keinen Graph und keinen Ordnerbaum mehr (schon vorher so entschieden, ADR 0026).
