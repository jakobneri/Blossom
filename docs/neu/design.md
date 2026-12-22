# Design der neuen Oberfläche

Der Bildschirm besteht aus Farbfeldern, die sich in einem Punkt treffen. Es gibt kein Menü, keine Seitenleiste, keine Karten und keine Icons. Werte stehen als CSS-Variablen in [`tokens.css`](../../web/src/neu/stil/tokens.css), Farben, Schriften und Bewegung kommen aus den [Einstellungen](konfiguration.md).

## Zeichen

| Zeichen | Bedeutung |
|---|---|
| Farbe | das Feld, zu dem etwas gehört |
| Weiß (`--new`) | neu, bis es gelesen ist |
| Schwarz (`--dot`) | der Punkt, Getipptes, Befehle, was man gerade verschiebt, alles aus dem Code |
| Unterstrichen | führt zu einem Eintrag im selben Feld |
| In der Farbe eines anderen Felds | führt zu einem Eintrag dort |
| Blass (`--replaced`) und durchgestrichen | durch etwas Neueres ersetzt |

Farbe trägt nie allein die Bedeutung: Neues heißt auch „neu“, Ersetztes ist auch durchgestrichen, Verweise nennen ihr Ziel.

## Der Punkt

| | Rechner | Handy |
|---|---|---|
| Durchmesser | 92 px | 76 px |
| Lage beim Start | Mitte, 51,5 % der Breite, 54 % der Höhe | Mitte 50 px vom rechten oder linken Rand (`ui.side`), 53,5 % der Höhe |

- **Tippen** öffnet die Leiste für Suche und Eingabe. Lostippen auf der Tastatur ebenso.
- **Ziehen** verschiebt die Felder mit. Loslassen öffnet ein Feld, das groß genug ist, sonst geht der Punkt zurück.
- **Tippen auf ein Feld** öffnet es, der Punkt wandert an den Rand.
- Im Punkt blinkt ein Strich (`dot_pulse`).

### Nicht zugeordnete Einträge

- Gibt es welche, steht am Punkt ein Hinweis, z. B. „3 nicht zugeordnet“. Bei null fehlt er, der Punkt sieht dann aus wie oben.
- Der Hinweis hat die Farben des Punkts, mindestens 44 px Höhe und liegt innerhalb des Fensters. Er ist kein Feld und nimmt keinem Feld Fläche weg.
- Während Ziehen, Tippen und bei geöffneter Tastatur ist er ausgeblendet.
- Antippen öffnet eine Liste. Dort lässt sich jeder Eintrag einem Feld oder Thema zuordnen, auch mehrere auf einmal. Gibt es einen Vorschlag, steht er am Eintrag und lässt sich mit einem Tipp übernehmen.
- In der Suche stehen Treffer ohne Feld als eigene Gruppe unter den Feldern, auf der Fläche des Punkts.

## Farben

- Jedes Feld hat vier Töne: Tag, Tag groß, Abend, Abend groß. Große Flächen sind ruhiger, damit lange Texte lesbar bleiben (`calm`). Der Server liefert sie fertig als `tones`.
- Text auf einem Feld ist schwarz oder weiß, je nachdem, was besser lesbar ist. Ziel ist Kontrast 4,5.
- Die Einstellungen liegen auf `--settings` mit Text in `--settings-ink`, Nebensächliches in `--settings-quiet`, Regler auf `--settings-track`.

## Schrift

| Rolle | Standard | Einsatz |
|---|---|---|
| Überschrift | Blossom Heros 700, Laufweite -0,036 em, Zeilenhöhe 1 | Feldnamen, Titel, Themen |
| Text | Atkinson Hyperlegible Next 500, Zeilenhöhe 1,5 | alles andere |
| Code | Atkinson Hyperlegible Mono 500, Laufweite -0,03 em, 0,9 em | Befehle, Code |

- Feldnamen füllen ihr Feld so groß wie möglich und bleiben einzeilig. Feldname und Text stehen an derselben linken Kante.
- Größen auf einer Seite, Rechner und Handy: Einleitung 26 und 19 px, Text 18 und 17 px, neuester Eintrag 37 und 23 px, Themen 29 und 20 px, Titel in Einträgen 32 und 25 px. `ui.fonts.size` skaliert alle im Verhältnis zu 18.
- Zeilen im Fließtext höchstens 42 em breit.

## Abstände und Größen

| Token | Rechner | Handy bis 900 px |
|---|---|---|
| `--edge`, Abstand zum Fensterrand | 40 px | 18 px |
| `--edge-neighbour`, Abstand zum Nachbarfeld | 30 px | 15 px |
| `--touch`, kleinste Fläche zum Antippen | 44 px | 44 px |

Flächen sind eckig. Rund sind nur der Punkt, die Leiste und Knöpfe darin.

## Bewegung

- Dauer und Kurve je Bewegung stehen in `ui.motion`, im Web als `--motion-*`.
- Text erscheint erst, wenn die Felder zu etwa 93 % am Ziel sind.
- Bei reduzierter Bewegung sind alle Dauern 0, auch der Strich im Punkt steht still.

## Bedienung ohne Maus

- Jedes Feld und jeder Befehl ist mit Tab erreichbar, der Fokus ist ein 3 px breiter Rahmen.
- Escape geht einen Schritt zurück, im Browser auch „Zurück“.
- Zu jeder Geste gibt es einen Weg über Antippen.
