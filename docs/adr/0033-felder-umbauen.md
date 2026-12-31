# 0033: Blossom baut Felder um

- Status: angenommen (Server 0.6.36, Migration 30)
- Datum: 2026-12-31

Ergänzt [ADR 0032](0032-felder-aus-dem-inhalt.md) und löst dessen Regel ab, dass ein vom Nutzer geändertes Feld für Blossom unantastbar ist: Statt „angefasst = unantastbar“ gilt jetzt das Schloss.

## Kontext

ADR 0032 lässt Felder aus dem Inhalt entstehen und leere, selbst angelegte wieder verschwinden. Auf Dauer reicht das nicht: Zwei Felder können dasselbe meinen, ein Feld kann übergroß werden, ein anderes kaum noch genutzt. Felder sollen mehr, weniger oder andere werden, wenn sich der Inhalt ändert.

## Entscheidung

1. **Drei Umbauten, regelbasiert, ohne Modell und ohne Agent** (Einträge, Themen, Erwähnungen von Entitäten und `part_of` genügen):
   - **Zusammenlegen:** Zwei Felder mit je mindestens 3 Einträgen, deren Einträge fast dieselben Entitäten erwähnen (Kosinus-Ähnlichkeit der Erwähnungen mindestens 0,6, je mindestens 3 Entitäten), werden eins: das kleinere geht im größeren auf (Id, Farbe und Platz des größeren bleiben).
   - **Teilen:** Ein Feld mit mindestens 25 Einträgen und mindestens 40 % aller zugeordneten Einträge gibt sein größtes Thema (samt Unterthemen) als neues Feld ab, wenn dieses mindestens 10 Einträge und 30 % des Felds hat, dem Feld mindestens 8 bleiben und der Name (höchstens 14 Zeichen) frei ist. Es sind höchstens 8 Felder.
   - **Auflösen:** Ein Feld mit 1 bis 2 Einträgen, an dem 30 Tage nichts geändert wurde, geht ins ähnlichste Feld (Ähnlichkeit mindestens 0,3) oder, wenn es keines gibt, werden seine Einträge „nicht zugeordnet“ (und können dann nach ADR 0032 neue Felder werden). Nur mit mindestens 3 Feldern.
   Erst ab 30 zugeordneten Einträgen im Workspace.
2. **Ruhig:** Höchstens ein Umbau je Lauf, mindestens 7 Tage Abstand, geprüft höchstens einmal am Tag und nur, wenn der Nutzer selbst die Übersicht lädt, nie auf Ruf eines Agenten. Farben, Plätze und Gewichte der übrigen Felder ändern sich nie; ein neues Feld kommt ans Ende.
3. **Schloss je Feld** (`lock = true` in `[[ui.fields]]`, „Bleibt so“): Ein Feld mit Schloss wird nicht aufgelöst, nicht mit einem anderen zusammengelegt (weder als aufgenommenes noch, beim Teilen, als abgebendes). Dasselbe gilt für Felder mit gesperrten Einträgen (Knopf am Eintrag) oder mit festen Regeln des Nutzers, und für Themen mit gesperrten Einträgen beim Teilen. Gesperrte Einträge und feste Regeln werden nie verschoben. Regeln auf Themen ziehen mit dem Thema um. Das Schloss ersetzt die Regel aus ADR 0032, dass jede Änderung des Nutzers `auto` entfernt: `auto` bedeutet weiter nur „leer entfernen“, ein Umbau betrifft auch vom Nutzer angelegte Felder ohne Schloss.
4. **Protokoll und Rücknahme:** Jeder Umbau steht in `field_reshape` (Art, Begründung mit Namen, Zahl der Einträge, Ähnlichkeit, alles zum Zurücksetzen) und im Audit (`field.reshape`, `field.reshape.undo`). `GET /fields/reshapes` listet die letzten 50, `POST /fields/reshapes/{id}/undo` nimmt einen zurück (nur Nutzer): Felder, Zuordnung der Themen, direkt gesetzte Einträge und Regeln kommen zurück. Was der Nutzer seither selbst anders gesetzt hat, bleibt. Ein zurückgenommener Umbau kommt nicht wieder (Kennung im Protokoll).
5. **Schalter:** `ui.fields_reshape` (Standard an) gilt nur zusammen mit `ui.fields_auto`. Bestehende Instanzen ändern sich nicht: Wer `ui.fields_auto = false` hat (auch alle, denen ADR 0032 beim Start die fünf Felder fest geschrieben hat), bekommt einmalig (Markierung `fields-pinned-reshape-v1`) auch `ui.fields_reshape = false`. Wer die Automatik einschaltet, schaltet den Umbau also bewusst separat ein.
6. **Keine neuen Rechte für Agenten.** Sie können weder umbauen noch zurücknehmen (`UserOnly`); Felder bleiben Sache des Nutzers und der Automatik.

## Folgen

- Die Schwellen stehen als Konstanten in `reshape.rs` und sind absichtlich eher hoch; sie lassen sich nach Erfahrung ändern, ohne das Protokoll zu ändern.
- Android kennt `lock` und schickt es beim Speichern der Feld-Liste mit; Schalter, Schloss und Protokoll gibt es bisher nur in den Web-Einstellungen. In der App fehlen: Schloss je Feld, die beiden Schalter, das Protokoll mit Rücknahme.
