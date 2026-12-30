// Erfundene Beispieldaten für den Dev-Server und die Vorschau. Nichts davon stammt aus echten Beständen.
// Farben, Reihenfolge und Gewichte der Felder folgen dem Konzept (docs/neu/design.md).

export interface SampleEntry {
  title: string
  /** Markdown: Absatz, nummerierte Schritte, `Befehle`, [[Verbindungen]]. */
  text: string
  /** Neu, bis es gelesen ist; von einem Agenten geschrieben. */
  fresh?: boolean
  author?: 'agent' | 'user' | 'import'
  /** Vor so vielen Tagen zuletzt geändert. */
  days?: number
  /** Durch einen neueren Eintrag ersetzt. */
  expired?: boolean
  /** Titel des neueren Eintrags, der diesen ersetzt. */
  replaced_by?: string
}

export interface SampleField {
  id: string
  name: string
  color: string
  /** Gewicht am Tag und am Abend, wie im Konzept. */
  day: number
  evening: number
  topics: { name: string; entries: SampleEntry[] }[]
}

const e = (title: string, text: string, more: Partial<SampleEntry> = {}): SampleEntry => ({ title, text, ...more })

const CORE: SampleField[] = [
  {
    id: 'privat', name: 'Privat', color: '#f7bccb', day: 15, evening: 18,
    topics: [
      { name: 'Auto', entries: [
        e('Winterreifen wechseln', 'Die Winterreifen kommen Mitte Oktober drauf. Der Termin in der Werkstatt dauert eine knappe Stunde, wenn man vorher anruft. Die Sommerreifen bleiben dort eingelagert.', { author: 'agent', fresh: true, days: 1 }),
        e('Fahrzeugschein und Versicherung', 'Die Versicherung läuft zum Jahresende und verlängert sich von selbst. Ein Vergleich lohnt sich im November, danach ist die Kündigungsfrist vorbei.', { author: 'user', days: 20 }),
        e('Ölstand prüfen', 'Der Ölstand wird bei kaltem Motor auf ebenem Boden gemessen. Liegt er zwischen den Markierungen, ist nichts zu tun. Nachgefüllt wird mit dem Öl aus dem Handbuch, nie mit dem aus dem Regal.', { author: 'agent', days: 40 }),
      ] },
      { name: 'Verkehr', entries: [
        e('Monatskarte kündigen', 'Die Monatskarte lässt sich bis zum 20. zum Monatsende kündigen, online im Kundenkonto oder per Brief. Eine Bestätigung kommt per Mail.', { days: 12 }),
        e('Fahrrad zur Inspektion', 'Kette ölen, Bremsbeläge ansehen und den Luftdruck prüfen. Beim Händler um die Ecke sind es etwa 60 Euro, ein Termin ist nicht nötig.', { author: 'user', days: 33 }),
      ] },
      { name: 'Reisen', entries: [
        e('Packliste für das lange Wochenende', 'Ladekabel, Regenjacke, Ausweis, Stirnlampe und etwas Bargeld. Die Bahntickets stehen als PDF in der App, einen Ausdruck braucht niemand.', { days: 8 }),
      ] },
    ],
  },
  {
    id: 'gaming', name: 'Gaming', color: '#b79fff', day: 13, evening: 27,
    topics: [
      { name: 'Strategie', entries: [
        e('Eröffnung im Aufbauspiel', 'Zuerst zwei Holzfäller und ein Steinbruch, danach erst das zweite Wohnhaus. Wer früh Vorräte anlegt, übersteht den ersten Winter ohne Hunger.', { author: 'agent', days: 0 }),
        e('Tastenkürzel merken', 'Mit `Q` kopiert man ein Gebäude, mit `Strg+Z` nimmt man den letzten Bau zurück. Das Einrasten am Raster lässt sich mit `Alt` ausschalten.', { author: 'user', days: 15 }),
        e('Handelsrouten einrichten', 'Eine Route braucht zwei Häfen und mindestens ein Schiff. Beladen wird automatisch, wenn beide Häfen dieselbe Ware führen.', { days: 30 }),
      ] },
      { name: 'Brettspiele', entries: [
        e('Aufbauspiel zu viert: Eröffnung', 'Am Anfang zählen Holz und Lehm. Wer an eine Zahl mit hoher Wahrscheinlichkeit baut, kommt schneller zu Straßen. Der Hafen lohnt sich erst, wenn man eine Ware im Überfluss hat.', { days: 21 }),
        e('Spieleabend: Termine', 'Der Spieleabend ist jeden zweiten Freitag. Wer die Spiele mitbringt, wechselt, damit nicht immer dieselbe Person schleppt.', { author: 'user', days: 5 }),
      ] },
      { name: 'Konsole', entries: [
        e('Speicherstände sichern', 'Die Speicherstände liegen in der Cloud, aber nur für das aktuelle Spiel. Vor einem Update lohnt sich eine Kopie auf den USB-Stick.', { days: 44 }),
      ] },
    ],
  },
  {
    id: 'netzwerk', name: 'Netzwerk', color: '#1fa97c', day: 19, evening: 17,
    topics: [
      { name: 'Testserver', entries: [
        e('Testserver auf kleiner Hardware', 'Ein kleiner Rechner mit sparsamer CPU braucht im Leerlauf nur wenige Watt. Für Tests, Dateien und ein paar Container reicht das. Ein großer Server wäre laut und teurer im Betrieb.', { author: 'agent', fresh: true, days: 0 }),
        e('Server startet nach Neustart nicht', 'Der Server bleibt nach einem Neustart aus, wenn im Startmenü die Reihenfolge der Laufwerke nicht stimmt. Die Option steht unter Boot. Danach startet er von selbst.', { author: 'agent', fresh: true, days: 1 }),
        e('Container aktualisieren', 'Zum Aktualisieren der Container reichen drei Schritte, ohne dass Daten verloren gehen:\n1. Neue Images laden. `docker compose pull`\n2. Container neu erstellen. `docker compose up -d`\n3. Alte Images entfernen. `docker image prune`', { author: 'user', days: 9 }),
        e('Festplatte meldet Fehler', 'Meldet die Platte Fehler, zuerst die Werte mit `smartctl -a /dev/sda` lesen. Steigen die neu zugewiesenen Sektoren, die Platte ersetzen und vorher alles sichern.', { days: 25 }),
      ] },
      { name: 'Fernzugriff', entries: [
        e('Anmeldung per Schlüssel', 'Die Anmeldung per Passwort ist abgeschaltet, nur Schlüssel gelten. Neue Schlüssel kommen in die Datei `~/.ssh/authorized_keys`.', { author: 'user', days: 60 }),
        e('Verbindung bricht ab', 'Bricht die Verbindung nach einigen Minuten ab, hilft ein Keep-Alive-Intervall von 30 Sekunden in der Konfiguration. Danach den Dienst neu laden.', { days: 14 }),
      ] },
      { name: 'Sicherung', entries: [
        e('Nächtliche Sicherung', 'Die Sicherung läuft jede Nacht um 4 Uhr auf einen zweiten Datenträger. Aufbewahrt werden sieben Tage, vier Wochen und sechs Monate.', { days: 11 }),
        e('Sicherung von Hand', 'Einmal im Monat alles von Hand auf eine Festplatte kopieren, die danach in den Schrank kommt.', { author: 'user', days: 120, replaced_by: 'Nächtliche Sicherung' }),
        e('Wiederherstellen testen', 'Einmal im Quartal ein Verzeichnis zurückholen und mit dem Original vergleichen: `restic restore latest --target /tmp/probe`. Klappt das, ist die Sicherung brauchbar.', { author: 'agent', days: 18 }),
      ] },
      { name: 'Funknetz', entries: [
        e('Kanalwahl', 'Im 2,4-GHz-Band nur die Kanäle 1, 6 oder 11, bei 5 GHz eine Breite von 80 MHz. Wer viele Nachbarn hat, nimmt besser 40 MHz, weil sich dann weniger Netze überlagern.', { days: 70 }),
      ] },
      { name: 'Tunnel', entries: [
        e('Profil auf dem Handy einrichten', 'Das Profil liegt als QR-Code bereit. Nach dem Scannen reicht ein Tipp auf den Schalter. Im eigenen Netz schaltet sich die Verbindung ab.', { days: 35 }),
      ] },
    ],
  },
  {
    id: 'projekte', name: 'Projekte', color: '#ff5a36', day: 22, evening: 25,
    topics: [
      { name: 'Webapp', entries: [
        e('Suchleiste: Treffer je Feld', 'Die Suche zeigt Treffer nach Feld gruppiert. Das stärkste Feld bekommt die meiste Fläche, der beste Treffer steht mit ganzem Text oben. Ein Tipp auf einen Befehl kopiert ihn.', { author: 'agent', fresh: true, days: 0 }),
        e('Schriften laden', 'Die Schriften liegen als woff2 im Build. Gemessen wird erst, wenn sie geladen sind, sonst springen Namen beim ersten Bild.', { author: 'user', days: 4 }),
        e('Dunkler Modus am Abend', 'Ab 20 Uhr gelten die dunklen Töne. Die Farben der Felder bleiben erkennbar, nur die Flächen werden ruhiger.', { days: 16 }),
      ] },
      { name: 'Werkstatt', entries: [
        e('Regal bauen', 'Vier Bretter, zwei Seitenwände und eine Rückwand aus dünnem Sperrholz. Die Böden sitzen auf Dübeln, damit man sie später umsetzen kann.', { days: 28 }),
        e('Lötstation einstellen', 'Für bleifreies Lot reichen 350 Grad. Die Spitze vor dem Ablegen mit frischem Lot benetzen, dann hält sie länger.', { author: 'agent', days: 45 }),
      ] },
      { name: 'Skripte', entries: [
        e('Konfiguration neu laden', 'Die Einstellungen stehen in einer Datei mit Schlüssel und Wert. Nach jeder Änderung muss das Skript neu starten, sonst bleibt der alte Stand aktiv.', { days: 52 }),
      ] },
    ],
  },
  {
    id: 'arbeit', name: 'Arbeit', color: '#b4c3d0', day: 31, evening: 13,
    topics: [
      { name: 'Besprechungen', entries: [
        e('Wöchentliche Runde vorbereiten', 'Die Runde dauert 30 Minuten. Drei Punkte pro Person genügen: was lief, was kommt, wo hakt es. Das Protokoll schreibt reihum jemand anderes.', { author: 'agent', fresh: true, days: 1 }),
        e('Einladung mit Agenda', 'Eine Einladung ohne Agenda wird oft zur Plauderei. Zwei Zeilen zum Ziel reichen und sparen später die Hälfte der Zeit.', { days: 9 }),
        e('Raum und Technik', 'Raum und Bildschirm einen Tag vorher buchen und das Kabel testen. Für Gäste liegt das Passwort für das Gastnetz am Empfang.', { author: 'user', days: 22 }),
      ] },
      { name: 'Berichte', entries: [
        e('Monatsbericht in vier Schritten', 'Der Bericht ist in einer Stunde fertig, wenn die Zahlen schon bereitliegen:\n1. Zahlen aus der Tabelle exportieren. `export --monat`\n2. Auffälligkeiten markieren.\n3. Drei Sätze Zusammenfassung schreiben.\n4. Als PDF ablegen und kurz an die Runde schicken.', { days: 11 }),
        e('Vorlage für Berichte', 'Die Vorlage hat Deckblatt, Zusammenfassung und Anhang. Siehe auch [[Monatsbericht in vier Schritten]].', { days: 11 }),
      ] },
      { name: 'Ablage', entries: [
        e('Ordnerstruktur im Team', 'Oben stehen Jahr und Projekt, darunter Entwürfe, Final und Material. Dateien heißen nach dem Muster Datum, Thema, Version.', { days: 19 }),
      ] },
      { name: 'Reisekosten', entries: [
        e('Belege sammeln', 'Belege am selben Tag fotografieren und in den Monatsordner legen. Am Monatsende rechnet man in einem Zug ab, statt einzelne Zettel zu suchen.', { days: 38 }),
      ] },
      { name: 'Weiterbildung', entries: [
        e('Kurs beantragen', 'Der Antrag braucht Titel, Kosten und einen Satz zum Nutzen. Eine Zusage kommt meist innerhalb einer Woche, die Buchung erfolgt danach selbst.', { author: 'agent', days: 24 }),
      ] },
    ],
  },
]

/** Weitere Felder für 8 und 12, in der Reihenfolge des Konzepts eingefügt. */
const EXTRA: SampleField[] = [
  { id: 'haus', name: 'Haus', color: '#ffc629', day: 12, evening: 12, topics: [
    { name: 'Wartung', entries: [e('Heizkörper entlüften', 'Zum Entlüften den Heizkörper ganz aufdrehen, das Ventil mit dem Schlüssel öffnen und warten, bis Wasser kommt. Danach den Druck der Anlage prüfen.', { author: 'agent', days: 0 })] },
    { name: 'Garten', entries: [e('Beete im Herbst', 'Im Herbst die Beete abräumen, Kompost ausbringen und Gründüngung säen. Die Erde bleibt so locker und das Unkraut hat weniger Platz.', { days: 30 })] },
    { name: 'Werkzeug', entries: [e('Akkuschrauber laden', 'Der Akku nie leer lagern und alle paar Monate einmal nachladen. Die Ladeschale steht im Regal über der Werkbank.', { days: 50 })] },
  ] },
  { id: 'lernen', name: 'Lernen', color: '#62b4ff', day: 12, evening: 12, topics: [
    { name: 'Prüfung', entries: [e('Lernplan bis zur Prüfung', 'Pro Woche zwei Themen, am Samstag Wiederholung. Die letzte Woche bleibt für alte Prüfungsaufgaben frei.', { days: 7 })] },
    { name: 'Rust', entries: [e('Ownership in drei Sätzen', 'Jeder Wert hat genau einen Besitzer. Wird der Besitzer ungültig, ist der Wert weg. Ausleihen geht mit Referenzen, aber nie gleichzeitig veränderbar und mehrfach.', { author: 'agent', days: 1 })] },
    { name: 'Englisch', entries: [e('Vokabeln mit Karten', 'Zehn neue Karten am Tag, die alten werden nach wachsenden Abständen wiederholt. Wer eine Karte dreimal falsch hat, schreibt einen eigenen Satz dazu.', { days: 26 })] },
  ] },
  { id: 'kochen', name: 'Kochen', color: '#bfd941', day: 12, evening: 12, topics: [
    { name: 'Rezepte', entries: [e('Brot ohne Kneten', 'Mehl, Wasser, Salz und eine Prise Hefe, zwölf Stunden stehen lassen, dann im vorgeheizten Topf bei 240 Grad backen. Die ersten 30 Minuten mit Deckel.', { days: 13 })] },
    { name: 'Vorrat', entries: [e('Vorratsliste', 'Immer im Haus: Nudeln, Reis, Linsen, Tomaten aus der Dose und Zwiebeln. Die Liste hängt an der Tür, damit nichts doppelt gekauft wird.', { days: 40 })] },
  ] },
  { id: 'musik', name: 'Musik', color: '#53cbc8', day: 12, evening: 12, topics: [
    { name: 'Gitarre', entries: [e('Akkorde für den Anfang', 'Mit Em, Am, C, G und D lassen sich hunderte Lieder spielen. Zuerst langsam wechseln, erst dann schneller werden.', { days: 17 })] },
    { name: 'Platten', entries: [e('Plattenspieler einstellen', 'Der Tonarm wird auf 2 Gramm Auflagekraft gestellt, die Antiskating-Einstellung auf denselben Wert.', { days: 66 })] },
  ] },
  { id: 'sport', name: 'Sport', color: '#cf8550', day: 12, evening: 12, topics: [
    { name: 'Laufen', entries: [e('Lauf-Plan für zehn Kilometer', 'Drei Läufe pro Woche, einer davon langsam und lang. Jede Woche höchstens zehn Prozent mehr, alle vier Wochen eine ruhige Woche.', { days: 10 })] },
    { name: 'Rad', entries: [e('Reifendruck', 'Auf der Straße 5 bar, im Gelände 2,5 bar. Zu viel Druck macht auf nasser Straße unsicher.', { days: 20 })] },
  ] },
  { id: 'reisen', name: 'Reisen', color: '#d9c39b', day: 12, evening: 12, topics: [
    { name: 'Italien', entries: [e('Nachtzug im Sommer', 'Der Nachtzug fährt nur zwischen Juni und September. Liegeplätze früh buchen, weil sie schnell weg sind.', { days: 55 })] },
  ] },
  { id: 'foto', name: 'Fotos', color: '#ff6fb0', day: 12, evening: 12, topics: [
    { name: 'Objektive', entries: [e('Festbrennweite 35 Millimeter', 'Für Alltag und Reisen reicht eine Festbrennweite mit 35 Millimetern. Sie ist leicht und lichtstark, den Zoom ersetzt man durch zwei Schritte nach vorn.', { days: 33 })] },
  ] },
]

/** Felder für 0 bis 12 (0: wie eine neue Instanz): die fünf Startfelder, dazwischen die weiteren in der Reihenfolge des Konzepts. */
export function sampleFields(count: number): SampleField[] {
  const n = Math.min(12, Math.max(0, count))
  if (n === 0) return []
  if (n <= 5) {
    const order = [4, 3, 2, 0, 1] // Arbeit, Projekte, Netzwerk, Privat, Gaming zuerst weglassen von hinten
    const keep = new Set(order.slice(0, n))
    return CORE.filter((_, i) => keep.has(i))
  }
  const extra = EXTRA.slice(0, n - 5)
  return [...CORE.slice(0, 3), ...extra, ...CORE.slice(3)]
}

/** Einträge ohne Feld; der erste hat einen klaren Vorschlag, der letzte keinen. */
export const UNASSIGNED: SampleEntry[] = [
  e('Ersatzkanal für das Funknetz', 'Ist Kanal 6 überfüllt, auf Kanal 11 wechseln und die Kanalwahl nach einer Woche noch einmal prüfen.', { author: 'agent', fresh: true, days: 1 }),
  e('Bremsbeläge bestellen', 'Vor der nächsten Inspektion neue Bremsbeläge für das Fahrrad bestellen, die alten halten noch zwei Monate.', { days: 3 }),
  e('Idee vom Dienstag', 'Kurz aufgeschrieben, noch ohne Zusammenhang.', { days: 6 }),
]
