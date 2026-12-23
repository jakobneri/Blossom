# Status der Pakete

**Phase 0 fertig; S1a, W1, A0, W3a, W4 startklar.**

Es gilt der Stand auf `main`. Wer ein Paket abliefert, setzt im eigenen PR seine Zeile auf „fertig“ und Pakete, die dadurch beginnen können, auf „startklar“. Gültig wird das mit dem Merge.

Werte: offen, startklar, in Review, fertig.

| Paket | Inhalt | Braucht | Status |
|---|---|---|---|
| Phase 0 | Entscheidung, Vertrag, Konfiguration, Web-Gerüst, Engine, Android-Vorlage | – | fertig |
| S1a | Server-Kern: gelesen, Treffer je Feld, Vorschläge, Themen, Ableitung | Phase 0 | startklar |
| S1b | Server: Rechte je Agent, Sperre, Sichtbarkeit je Feld, Einstellungs-Verlauf, Schrift-Upload, Code-Signaturen (Server 0.6.2) | S1a | fertig |
| W1 | Web-Kern: Felder, Punkt, Suche, Speichern, Eintrag | Phase 0 | startklar |
| W2 | Web: Bearbeiten, Verschieben, Papierkorb | S1a, W1 | offen |
| W3a | Web: Einstellungen, erster Teil | Phase 0 | fertig |
| W3b | Web: Einstellungen, zweiter Teil | W3a, S1b | in Review |
| W4 | Web: Code-Suche und Teams | Phase 0; Signaturen aus S1b | fertig |
| A0 | Android: Felder und Bewegung auf einem echten Gerät gemessen | Phase 0 | startklar |
| A1 | Android-Kern | A0, S1a | fertig (PR 244 bis 254); seit der Freischaltung im Release Standard, die alte Oberfläche bleibt über die Einstellungen erreichbar |
| A2 | Android: Einstellungen, Bearbeiten, Code, Teams | A1, S1b | fertig bis auf Kurven und Schriftfarben der Felder (nur im Web); Test-APKs laufen auf dem Gerät |
| T | Texte gegen das Glossar prüfen | W3b, W4, A2 | offen |
| R | Rollback-Probe mit Snapshot auf einer Kopie | T | offen |
| Umstieg | `/neu` wird Standard, alte Oberfläche bleibt als Rückweg (Code noch nicht entfernt) | R | in Prüfung |
