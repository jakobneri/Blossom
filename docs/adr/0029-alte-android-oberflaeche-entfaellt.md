# 0029: Die alte Android-Oberfläche entfällt

- Status: angenommen
- Datum: 2026-12-24

Ersetzt den Teil von [ADR 0007 (Android-App)](0007-android-app.md), der Screens, WebView für Graph und Statistik und die Outbox für Notizen beschreibt.

## Kontext

Seit 0.8.0 öffnet die App die neue Oberfläche (ADR 0026). Der Nutzer hat sie getestet und freigegeben und die Entfernung des alten Codes beauftragt. Die alte Oberfläche (Ordner, Notiz, Suche, Wissen, Graph und Statistik als WebView) wird nicht mehr gebraucht; 3D-Graph und Ordneransicht entfallen auch im Web.

## Entscheidung

- Die alten Screens, die WebView-Seiten, die Markdown-Darstellung, die Farben aus `ui.colors` für die alte Oberfläche und der Wechsel zur alten Oberfläche sind entfernt. Es gibt keinen Rückweg in der App.
- Die Schnellnotiz (Teilen-Menü, App-Shortcut) schreibt in die Warteschlange der neuen Oberfläche. Der Server ordnet zu. Das Tag-Feld entfällt.
- Notizen, die eine App vor 0.8.0 noch nicht gesendet hatte, werden beim nächsten Start in diese Warteschlange übernommen (gleiche ID, Tags als `#tag` am Ende des Textes). Room bleibt nur dafür und kann entfallen, wenn keine Installation älter als 0.8.0 mehr übrig ist.
- Anmeldung, Update-Prüfung (ADR 0024, 0025) und die Warteschlange für neue Einträge und Zuordnungen bleiben.
- Das Verschieben ohne Netz gehört dazu (PR 292): Zuordnungen warten mit den Versionen der Einträge. Lehnt der Server mit 409 ab, gilt die neuere Änderung.

## Folgen

- Weniger Code, kein zweites Design, keine WebView.
- Wer den alten Stand braucht, installiert die APK 0.7.2 neu; sie hat denselben Schlüssel.
