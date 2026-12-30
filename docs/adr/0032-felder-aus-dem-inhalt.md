# 0032: Felder entstehen aus dem Inhalt

- Status: angenommen (Server 0.6.35)
- Datum: 2026-12-30

Ändert ADR 0026, Punkt „fünf Startfelder“.

## Kontext

Jede neue Installation bekam die fünf Felder Privat, Gaming, Netzwerk, Projekte und Arbeit, die aus der ersten Instanz stammen. Wer anders arbeitet, musste sie erst löschen. Felder sollen sich am eigenen Inhalt orientieren und auf Dauer mitwachsen.

## Entscheidung

1. **Eine neue Instanz hat 0 Felder.** Fehlt `[[ui.fields]]` in der Datei, gibt es keine Felder. Auch eine leere Liste ist gültig. Startseite, Punkt, Suche und Speichern funktionieren ohne Felder; Einträge sind dann „nicht zugeordnet“.
2. **Blossom legt Felder aus dem Inhalt an, ohne Nachfrage, ohne Modell und ohne Agent.** Sobald mindestens 3 Einträge ohne Feld unter demselben Wort stehen, entsteht dafür ein Feld und die Einträge werden dort eingeordnet (die bestehende Ableitung aus ADR 0026, Punkt 5). Das Wort ist bei Notizen der erste sinnvolle Ordner des Pfads, bei Agent-Wissen das oberste Thema (`part_of`) der erwähnten Entitäten; Personen zählen nicht. Der Name darf höchstens 14 Zeichen haben. Neue Felder bekommen die nächste freie Farbe und Gewicht 1. Bis zu 8 Felder legt Blossom selbst an; mehr darf nur der Nutzer. Bei Gleichstand entscheidet der Name, damit sich nichts von Lauf zu Lauf ändert. Es verschiebt sich nie ein vorhandener Eintrag, kein Feld wird umbenannt.
3. **Felder schrumpfen mit.** Ein von Blossom angelegtes Feld (`auto = true` in der Datei) verschwindet wieder, wenn es keine Einträge und keine Themen mehr hat. Jede Änderung des Nutzers an einem Feld (Name, Farbe, Gewicht) entfernt `auto`; ab dann gehört das Feld dem Nutzer und bleibt. Der Schalter `ui.fields_auto` (Standard an) schaltet alles aus.
4. **Wann das läuft:** nur wenn der Nutzer selbst die Übersicht lädt (`GET /fields` mit Schreibrecht), nie auf Ruf eines Agenten, und nur, wenn sich Zahl der Einträge, der offenen Einträge oder der Felder seit dem letzten Lauf geändert hat. Kein Polling. Agenten dürfen Felder deshalb weiterhin nicht anlegen (ADR 0026); sie können nur über Namen im Inhalt mittelbar ein Wort liefern, und Blossom legt das Feld erst an, wenn der Nutzer die Übersicht öffnet.
5. **Bestehende Instanzen ändern sich nicht.** Einmal beim Start (Markierung `fields-pinned-v1`) schreibt Blossom in jedem Workspace, in dem schon etwas einem Feld oder Thema zugeordnet ist und der keine Feld-Liste in der Datei hat, die fünf bisherigen Felder samt Farben und Gewichten fest in die Datei und setzt `ui.fields_auto = false`. Wer das Wachsen dort will, schaltet es in den Einstellungen ein. Leere Instanzen und Workspaces ohne Zuordnung bleiben bei 0 Feldern.
6. Die Grenze „1 bis 12“ wird zu „0 bis 12“.

## Folgen

- Eine frische Instanz, in der schon etwas zugeordnet wurde (etwa weil die Ableitung gegen die Startfelder lief), bekommt beim Update die fünf Felder und kann sie unter Einstellungen → Felder löschen.
- Teams ohne eigene Datei starten ebenfalls ohne Felder und wachsen mit dem Inhalt.
- Wer eine Liste von Feldern vorgeben will, setzt `ui.fields` und `ui.fields_auto = false`.
