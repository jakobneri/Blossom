# Konfiguration der neuen Oberfläche

Alles Sichtbare ist einstellbar: in der Oberfläche, als Datei (TOML) und per MCP. Alle drei schreiben dieselbe Einstellungs-Datei des Nutzers ([ADR 0012](../adr/0012-einstellungs-datei.md)). Die Werte gelten für Web und Android gemeinsam.

Die Datei enthält nur Abweichungen. Was fehlt, gilt als Standard, und jeder Wert lässt sich einzeln zurücksetzen.

## Schlüssel

Farben sind `"#rrggbb"` oder `"oklch(L C H)"` (L 0 bis 1 oder in %, C 0 bis 0.4, H 0 bis 360).

### `[ui]`

| Name | Standard | Möglich |
|---|---|---|
| `side` | `"right"` | `"right"`, `"left"`: Seite des Punkts am Handy |

### `[[ui.fields]]`

0 bis 12 Blöcke in der Reihenfolge um den Punkt, empfohlen bis 8. Fehlen sie ganz, gibt es keine Felder: Eine neue Instanz startet so, und Blossom legt Felder aus dem Inhalt an ([ADR 0032](../adr/0032-felder-aus-dem-inhalt.md)). Instanzen, die vorher schon Einträge in Feldern hatten, bekommen die fünf bisherigen Felder einmalig fest in die Datei.

| Name | Standard | Möglich |
|---|---|---|
| `id` | aus dem ersten Namen | 1 bis 32 Zeichen `a-z`, `0-9`, `-`; eindeutig, ändert sich nie |
| `name` | Pflicht | 1 bis 14 Zeichen, eindeutig |
| `color` | nächste freie Farbe der Palette | Farbe |
| `color_dark` | `"auto"`: aus `color` gerechnet | `"auto"` oder Farbe |
| `text`, `text_dark` | `"auto"`: Schwarz oder Weiß, was besser lesbar ist | `"auto"` oder Farbe |
| `weight_day`, `weight_evening` | `1.0` | 0.1 bis 5 |
| `lock` | `false` | `true`: „Bleibt so“. Blossom legt das Feld nicht mit einem anderen zusammen, teilt oder löst es nicht auf ([ADR 0033](../adr/0033-felder-umbauen.md)) |
| `auto` | `false` | `true`: von Blossom aus dem Inhalt angelegt. Blossom entfernt das Feld wieder, wenn es leer wird. Jede Änderung durch den Nutzer löscht das Merkmal |

Die fünf bisherigen Startfelder (nur noch für bestehende Instanzen und als Vorgabe beim Zurücksetzen von Farbe und Gewicht):

| `id` | `name` | `color` | Abend, gerechnet | `weight_day` | `weight_evening` |
|---|---|---|---|---|---|
| `privat` | Privat | `#f7bccb` | `#9b3a57` | 0.75 | 0.9 |
| `gaming` | Gaming | `#b79fff` | `#5a3fb4` | 0.65 | 1.35 |
| `netzwerk` | Netzwerk | `#1fa97c` | `#0b6549` | 0.95 | 0.85 |
| `projekte` | Projekte | `#ff5a36` | `#a32d12` | 1.1 | 1.25 |
| `arbeit` | Arbeit | `#b4c3d0` | `#33485a` | 1.55 | 0.65 |

Weitere Farben der Palette, in dieser Reihenfolge vergeben: `#ffc629`, `#62b4ff`, `#bfd941`, `#d9c39b`, `#53cbc8`, `#cf8550`, `#ff6fb0`.

Fehlt die `id`, bildet der Server sie beim Speichern aus dem Namen (`ä` wird `ae`, Rest wird `-`, bei Gleichheit mit `-2`) und schreibt sie in die Datei. Danach lässt sich der Name frei ändern.

### `ui.fields_auto`

`true` (Standard) oder `false`. Blossom legt Felder aus Einträgen ohne Feld an (ab 3 Einträgen unter einem Wort, bis 8 Felder) und entfernt selbst angelegte, leere Felder wieder. Es läuft nur, wenn der Nutzer die Übersicht lädt, nie auf Ruf eines Agenten. Bestehende Instanzen stehen auf `false`.

### `ui.fields_reshape`

`true` (Standard) oder `false`. Gilt nur mit `ui.fields_auto`. Blossom legt sehr ähnliche Felder zusammen, teilt ein zu großes Feld und löst ein kaum genutztes auf, höchstens einmal in 7 Tagen und nie bei Feldern mit Schloss, gesperrten Einträgen oder festen Regeln. Jeder Umbau steht im Protokoll (`GET /fields/reshapes`) und lässt sich zurücknehmen (`POST /fields/reshapes/{id}/undo`, nur Nutzer). Bestehende Instanzen mit ausgeschalteter Automatik stehen auf `false`.

### `[ui.colors]`

| Name | Standard | Möglich |
|---|---|---|
| `dot`, `dot_dark` | `"#0a0a0a"`, `"#f4f1ea"` | Farbe für Punkt, Leiste, Getipptes und Befehle |
| `new`, `new_dark` | `"#ffffff"`, `"#f4f1ea"` | Farbe der Markierung für Neues |
| `settings` | `"#0a0a0a"` | Farbe der Einstellungen |
| `calm` | `100` | 0 bis 100 %: wie viel ruhiger große Flächen werden |

Im selben Abschnitt stehen bis zum Umstieg die Farben der alten Oberfläche (`accent`, `background`, `text` …). Sie wirken nicht auf die neue.

### `[ui.filing]`

Wohin neue Einträge kommen. Das gilt für jeden Weg, auf dem der Server automatisch einsortiert (Speichern, Import, Ableitung), auch wenn ein Agent speichert. Ein ausdrückliches Ziel (`target`, `field`/`topic` bei MCP) gilt immer.

| Name | Standard | Möglich |
|---|---|---|
| `mode` | `"auto"` | `"auto"`, `"unsure"`, `"ask"` |
| `learn` | `true` | `true`, `false` |

- `auto`: wie in [vertrag.md](vertrag.md#speichern): feste Regel, Thema, Embedding über der Schwelle.
- `unsure`: feste Regel und Thema ordnen zu. Ein Embedding ordnet nur zu, wenn `confidence` mindestens 0,9 beträgt (Annahme), sonst bleibt der Eintrag nicht zugeordnet und `suggestion` ist gesetzt.
- `ask`: nur feste Regeln ordnen automatisch zu. Alles andere bleibt nicht zugeordnet, mit `suggestion`, wenn es einen gibt. Das Einsortieren übernimmt dann der Nutzer über den Punkt.
- `learn = true`: Einträge, die der Nutzer selbst zugeordnet oder verschoben hat (`origin: user`), zählen für Vorschläge als Beispiele. `false`: sie zählen nicht, Vorschläge stützen sich nur auf Regeln, Themennamen und Themeninhalt. Lernen legt nie selbst eine feste Regel an; das bleibt `rule_offer`.
- Die Sperre einzelner Einträge (nur per Knopf) und die offenen Themenrechte der Agenten sind bewusst keine Schalter. Schwellen für „doppelt“ und „verwandt“ stehen unter [Betriebswerte](#betriebswerte).

### `[ui.time]`

| Name | Standard | Möglich |
|---|---|---|
| `day_from`, `evening_from` | `"07:00"`, `"20:00"` | `"HH:MM"`, verschieden; Ortszeit des Geräts |
| `dark` | `"evening"` | `"evening"`, `"system"`, `"always"`, `"never"` |

`day_from` und `evening_from` bestimmen, welches Gewicht gilt. `dark` bestimmt nur die Farben: abends dunkel, wie das Betriebssystem, immer oder nie.

### `[ui.fonts]`

| Name | Standard | Möglich |
|---|---|---|
| `heading` | `"heros"` | `"heros"`, `"helvetica"`, `"archivo"`, `"anybody"`, `"atkinson"`, `"literata"` oder `"upload:<id>"` |
| `body` | `"atkinson"` | `"atkinson"`, `"literata"` oder `"upload:<id>"` |
| `code` | `"atkinson-mono"` | `"atkinson-mono"`, `"jetbrains-mono"` oder `"upload:<id>"` |
| `size` | `18` | 14 bis 26, Textgröße in px bzw. sp |

`"helvetica"` nutzt nur eine auf dem Gerät installierte Schrift, sonst springt Heros ein. Eigene Schriftdateien folgen mit S1b.

### `[ui.motion]`

| Name | Standard | Möglich |
|---|---|---|
| `reduce` | `"system"` | `"system"`, `"on"`, `"off"` |
| `speed` | `100` | 25 bis 400 %, Tempo für alles |

Je Bewegung ein Block `[ui.motion.<name>]`:

| Block | Bewegung | `duration_ms` | `curve` |
|---|---|---|---|
| `open` | Feld, Leiste oder Einstellungen öffnen | 640 | `[0.25, 1, 0.5, 1]` |
| `close` | zurück zum Start | 640 | `[0.25, 1, 0.5, 1]` |
| `search_morph` | Felder ordnen sich beim Tippen um | 380 | `[0.25, 1, 0.5, 1]` |
| `release` | Punkt nach dem Ziehen loslassen | 420 | `[0.25, 1, 0.5, 1]` |
| `drag_follow` | Namen folgen dem gezogenen Punkt | 120 | `[0.25, 1, 0.5, 1]` |
| `grow` | Feld unter der Maus wächst, `amount` = 16 (0 bis 60 %) | 260 | `[0.25, 1, 0.5, 1]` |
| `text` | Text blendet ein | 160 | `[0.25, 0.1, 0.25, 1]` |
| `dot_pulse` | Strich im Punkt blinkt, 0 = aus | 1100 | keine |

`duration_ms` ist eine ganze Zahl von 0 bis 3000, geteilt durch `speed` (200 % = halb so lang). `curve` sind vier Zahlen wie bei `cubic-bezier`: x von 0 bis 1, y von -1 bis 2.

## Beispiel

```toml
[ui]
side = "left"

[[ui.fields]]
id = "reisen"
name = "Reisen"
color = "#62b4ff"
weight_evening = 1.4

[[ui.fields]]
id = "garten"
name = "Garten"
color = "oklch(0.82 0.16 118)"
color_dark = "#3d4a12"

[ui.time]
evening_from = "19:30"
dark = "system"

[ui.motion]
speed = 120

[ui.motion.open]
duration_ms = 500
curve = [0.34, 1.56, 0.64, 1]
```

## Prüfregeln

**Abgelehnt (422)**, mit allen Problemen auf einmal: unbekannte Schlüssel, falsche Typen, Werte außerhalb der Grenzen, ungültige Farben, kein oder mehr als 12 Felder, doppelte `id` oder doppelter Name, gleiche Zeit für Tag und Abend.

**Abgelehnt (409 `field_not_empty`):** ein Feld verschwindet, in dem noch Themen oder Einträge liegen. Das gilt für jeden Weg: `set`, `reset` (auch `*`) und das Ersetzen der ganzen Datei. Eine geänderte `id` ist ein entferntes und ein neues Feld.

**Abgelehnt (403):** Agenten ändern `ui.fields`, auch mittelbar: `reset` mit `*`, der Schlüssel `ui` als Ganzes und das Ersetzen der ganzen Datei (`toml`) sind für Agenten 403, sobald sie die Felder berührten. Alle anderen Schlüssel dürfen sie wie bisher setzen, wenn ihnen das Recht `settings` bleibt.

**Gespeichert mit Hinweis** (`hints` in der Antwort):

| `code` | Wann |
|---|---|
| `many_fields` | mehr als 8 Felder: am Handy wird es eng |
| `low_contrast` | Text auf seiner Fläche unter Kontrast 4,5 |
| `similar_colors` | zwei Feldfarben liegen in OKLab weniger als 0,06 auseinander |
| `new_mark_hidden` | Markierung für Neues hat auf einem Feld weniger als Kontrast 1,3 |
| `font_missing` | eine gewählte eigene Schrift gibt es nicht mehr, es gilt der Standard |

Beim Lesen ist der Server nachsichtig (ADR 0012): Ein ungültiger Wert wird zum Standard, ein Feld ohne gültige `id` oder `name` wird übergangen, `warnings` nennt beides.

## Zugriff

- `GET /settings`: `values.ui` enthält immer alle Schlüssel, `values.ui.fields` die wirksame Liste. Neu ist `hints`.
- `PATCH /settings` mit `set`:
  - `"ui.fields": [ … ]` ersetzt die Liste, zum Anlegen, Entfernen und Ordnen.
  - `"ui.fields.<id>.<name>": Wert` ändert einen Wert eines Felds.
  - Alle anderen Schlüssel wie bisher, z. B. `"ui.motion.open.curve": [0.34, 1.56, 0.64, 1]`.
- `reset` nimmt auch `ui.fields.<id>.<name>`. Felder, die nur aus den bisherigen Startfeldern stammen, stehen nach dem Umstieg ohnehin vollständig in der Datei.
- `GET /settings/schema` zeigt die Schlüssel der neuen Oberfläche nur mit `?include=neu`. Die alte Einstellungsseite baut sich aus dem Schema und bliebe sonst nicht unverändert. Neue Arten: `any_color`, `time`, `curve`, `fields`.

## Verlauf und Rechte

Jede Änderung über `PATCH /settings` steht im Verlauf ([vertrag.md](vertrag.md#verlauf-der-einstellungen)), mit Urheber und alten Werten. Wer `PATCH /settings` ruft, sieht darin keine Rechte: Rechte je Agent liegen nicht in der Einstellungs-Datei und lassen sich über `set`, `reset` und `toml` nicht ändern. Agenten brauchen für Änderungen das Recht `settings`.

## Betriebswerte

Diese Werte gehören dem Server, nicht der Einstellungs-Datei des Nutzers. Die `config.toml` liefert sie weiterhin; änderbar sind sie über `GET` und `PATCH /server-config` nur für einen Nutzer mit Scope `admin`, und nur diese Schlüssel. Geänderte Werte stehen in `live-config.toml` im Datenverzeichnis und **überstimmen die `config.toml`** (`overridden: true` in der Antwort), die `config.toml` selbst wird nie geschrieben. Der Server lädt die Werte beim Schreiben neu.

| Schlüssel | Standard | Möglich | Einheit |
|---|---|---|---|
| `embed.similar_threshold` | `0.75` | 0,5 bis 1 | Ähnlichkeit |
| `embed.related_threshold` | `0.8` | 0,5 bis 1 | Ähnlichkeit |
| `embed.duplicate_threshold` | `0.95` | 0,5 bis 1 | Ähnlichkeit |
| `embed.unload_after_idle_secs` | `600` | 60 bis 1800, nie „nie“ | Sekunden |
| `limits.requests_per_minute` | `600` | 1 bis 6000 | Anfragen je Minute |
| `limits.auth_requests_per_minute` | `30` | 1 bis 600 | Anfragen je Minute |

Es gilt `similar_threshold <= related_threshold <= duplicate_threshold`, sonst 422. Beide Limits und die Entladezeit lassen sich über die Oberfläche nicht ausschalten: Die Anmelde-Bremse schützt vor dem Raten von Passwörtern und Tokens, und eine Entladezeit von „nie“ widerspricht dem Speicherziel (Leerlauf unter 50 MB). Wer ein Limit von Hand in der Datei auf 0 setzt, behält es, die Oberfläche zeigt es dann als „aus“ und lässt es nur auf einen gültigen Wert setzen.

Alles andere ist nie sichtbar und nie schreibbar: Secrets, Pfade, Ports, Adressen, Anmeldedaten. Weitere Schlüssel kommen nur über einen PR, der diese Liste ändert.

## Startseite

`/` leitet angemeldete Nutzer auf `/neu` weiter, sonst zeigt sie Anmeldung oder Einrichtung. Die alte Oberfläche (`/f/`) und der Schalter `ui.neu_enabled` sind seit Server 0.6.18 entfernt (ADR 0028); ein übrig gebliebener Eintrag in `blossom.toml` ist unschädlich und wird als unbekannter Schlüssel gemeldet. Der Rückweg zur alten Version geht über den Snapshot (`deploy/README.md`).

Zum Entwickeln ohne Server: `cd web && npm run dev`, dann `/neu?mock=1&felder=8` öffnen (1 bis 12 Felder, erfundene Daten). Den Mock-Schalter gibt es nur im Dev-Server.

## Je Gerät

`ui.side` und `ui.fonts.*` (`heading`, `body`, `code`, `size`) darf ein Gerät für sich überschreiben. Der Wert liegt **nur lokal auf dem Gerät**, nie auf dem Server, und geht vor. Fehlt er, gilt der Serverwert aus `GET /settings`.

- Web: `localStorage`, Schlüssel `blossom.neu.device`, JSON mit denselben Namen (`{"ui.side": "left", "ui.fonts.size": 20}`).
- Android: DataStore mit denselben Schlüsselnamen.
- Eine lokale Schrift `upload:<id>`, die es nicht mehr gibt, fällt auf den Serverwert zurück.
- „Für alle Geräte übernehmen“ ist ein `PATCH /settings` mit dem lokalen Wert und löscht den lokalen. „Zurücksetzen“ löscht nur den lokalen Wert.
- Agenten sehen und ändern lokale Werte nie.
- Alles andere gilt überall.

## Was die Clients abfangen

- Schwingt eine Kurve über, wird kein Feld schmaler als null, die übrigen teilen sich den Rest, und der Punkt bleibt im Fenster.
- Text erscheint erst, wenn die Felder zu etwa 93 % am Ziel sind.
- Kein Feld wird kleiner als 5 % der Fläche, am Handy 8,5 %, solange der Platz reicht.
- Bei `reduce = "system"` entscheidet das Betriebssystem. Bei reduzierter Bewegung springen die Felder ohne Übergang.
