# Android

Vorgaben für A0, A1 und A2. Die App ist komplett nativ (Compose), ohne eingebettete Webseiten. Aussehen und Zeichen stehen in [design.md](design.md), Texte im [Glossar](glossar.md), Endpunkte im [Vertrag](vertrag.md), Werte in der [Konfiguration](konfiguration.md). Hier steht nur, was am Handy anders ist.

## Vorlagen

Beide Dateien nach `android/` kopieren und dort weiterpflegen.

| Datei | Inhalt | Gegenstück im Web |
|---|---|---|
| [`Vertrag.kt`](android/Vertrag.kt) | Datenklassen für API und Einstellungen (`UiConfig`) | `web/src/neu/api-typen.ts` |
| [`Engine.kt`](android/Engine.kt) | Felder, Punkt, Ziehen, Zwischenbilder, Kurven | `web/src/neu/felder/engine.ts` |

Die Engine kennt weder Compose noch Pixel. Sie rechnet in dp, erst beim Zeichnen kommt die Dichte dazu. Bis 900 dp Breite gilt die Anordnung fürs Handy, darüber die mit dem Punkt in der Mitte. Ändert sich eine der beiden Fassungen, ändert sich die andere im selben PR.

## Ziele und Zurück

| Ziel | Dahin | Zurück führt |
|---|---|---|
| Start | App öffnen | aus der App |
| Feld | Feld antippen oder Punkt ziehen | zum Start |
| Eintrag | Zeile, Treffer oder Verweis antippen | dorthin, wo man herkam |
| Leiste für Suche und Eingabe | Punkt antippen | erst Tastatur zu, dann Leiste zu |
| Nicht zugeordnet | Hinweis am Punkt antippen | zum Start |
| Einstellungen | Befehl in der Suche | zum Start |
| Teilen und Quick-Capture | aus einer anderen App | in die andere App |

- Es gibt kein Menü und keine Leiste am unteren Rand. Der Zustand ist ein einfacher Stapel, eine Navigationsbibliothek ist nicht nötig.
- Die Zurück-Geste des Systems gilt überall. Getipptes geht dabei nicht verloren.
- Nach Drehen, Größenänderung oder Neustart durch das System steht die App wieder an derselben Stelle.

## Punkt und Daumen

- Der Punkt sitzt rechts, für Linkshänder links (`ui.side`, je Gerät überschreibbar). Lage und Größe liefert `startFrame`.
- Er liegt nah am Rand, dort beginnt auch die Zurück-Geste. Seine Fläche deshalb mit `systemGestureExclusion` ausnehmen, sonst lässt er sich nicht ziehen. Nur den Punkt, nicht den ganzen Rand.
- Bei offenem Feld liegt der Punkt unten in der Mitte über dem Fächer. Er und die Namen im Fächer bleiben über der Navigationsleiste des Systems.
- Gezeichnet wird randlos, auch unter Statusleiste und Kameraausschnitt. Text und Ziele zum Antippen halten die Systemränder ein (`WindowInsets.safeDrawing`).

## Gesten

| Geste | Wirkung | Weg ohne Geste |
|---|---|---|
| Feld antippen | öffnet das Feld | – |
| Punkt antippen | öffnet die Leiste | – |
| Punkt ziehen | verschiebt die Felder, loslassen öffnet ein Feld ab `OPEN_SHARE` | Feld antippen |
| Eintrag gedrückt halten und ziehen (A2) | verschiebt ihn in ein anderes Feld | „Verschieben“ im Eintrag |

Ziehen beginnt nach der Schwelle des Systems (`ViewConfiguration.touchSlop`). Gedrückthalten meldet sich mit einer kurzen Vibration.

## Mindestgrößen

- Alles zum Antippen ist mindestens 48 × 48 dp groß, auch wenn man weniger sieht. Das ist die Empfehlung von Android, im Web gelten 44 px.
- Ist ein Feld zu schmal für seinen Namen, bleibt es antippbar. Sein Name steht dann in der Beschreibung für TalkBack.
- Texte in sp. Bei 200 % Schriftgröße bleibt alles lesbar und erreichbar.

## Tastatur

- Es gilt die normale Systemtastatur mit Vorschlägen, Wischen, Spracheingabe und Autokorrektur. Die App zeichnet keine eigene und schaltet nichts davon ab.
- Die Leiste ist ein gewöhnliches Textfeld. Beim Öffnen bekommt es den Fokus, dann erscheint die Tastatur.
- Die Leiste sitzt direkt über der Tastatur und folgt ihr (`WindowInsets.ime`), auch bei schwebender oder geteilter Tastatur. Die Felder teilen sich den Platz darüber.
- Die Eingabetaste sucht, das Speichern ist ein eigener Befehl in der Leiste. Beim Schreiben eines Eintrags macht sie eine neue Zeile.
- Mit angeschlossener Tastatur öffnet Lostippen die Leiste, Escape geht zurück, Tab erreicht jedes Feld.

## Bewegung

- Je Bild genau ein `interpolate` mit `ease(curve, Zeit / Dauer)` aus `ui.motion`. Überschießende Kurven fängt die Engine ab, nicht noch einmal begrenzen.
- Vor jeder Bewegung `nearest` aufrufen, sonst drehen sich Felder einmal im Kreis.
- Den Wert der Bewegung erst beim Zeichnen lesen (`drawBehind`, `Canvas`), nicht beim Zusammensetzen. `Path`-Objekte wiederverwenden.
- Text erscheint ab `settledAt(curve)`, vorher stünde er kurz auf dem falschen Feld. Texte vorher messen, nicht je Bild.
- Bei `ui.motion.reduce = "system"` entscheidet die Animationsdauer des Systems (`Settings.Global.ANIMATOR_DURATION_SCALE`): Bei 0 ist alles sofort am Ziel, und der Strich im Punkt steht still.

## Bedienungshilfen

- Jedes Feld ist für TalkBack ein Knopf mit Name und Zahl der neuen Einträge, in der Reihenfolge der Felder. Eine Zeichenfläche allein ist unsichtbar, sie braucht eigene Semantik je Feld.
- Punkt, Hinweis am Punkt und jeder Befehl haben eine Beschreibung aus der Textdatei.

## A0: messen

Auf einem echten Gerät, Release-Build ohne Debugger, 1, 5, 8 und 12 Felder, mit der Standardkurve und einer überschießenden:

| Messwert | Ziel |
|---|---|
| Bilder über dem Zeitbudget beim Öffnen und Ziehen (`JankStats` oder Macrobenchmark) | höchstens 1 % |
| Dauer je Bild, 95. Perzentil | unter dem Budget des Bildschirms: 16,6 ms bei 60 Hz, 8,3 ms bei 120 Hz |
| Zeichnen in Ruhe | keine Bilder außer dem Strich im Punkt |
| Akku, 10 Minuten Benutzung | Zahl nennen, Vergleich mit der alten App |

Der Bericht nennt Gerät, Android-Version, Bildwiederholrate und die Zahlen. Danach wird entschieden, ob es so weitergeht.

## Was bleibt

Anmeldung, Outbox für neue Einträge ohne Netz, Teilen, Updates in der App. `ServerVersion.MIN` steigt mit A1 auf die Version, die S1a liefert. Release-Schlüssel gehören nicht in PRs, zum Testen genügt ein Debug-Build.
