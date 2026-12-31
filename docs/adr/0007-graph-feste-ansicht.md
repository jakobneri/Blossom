# 0007: Graph als feste Ansicht ohne Filter

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Die Spec sah im 3D-Graph ein- und ausblendbare Ebenen sowie Filter nach Ordner, Tag, Zeit und Herkunft vor, dazu „Farbe nach Typ oder Thema“ und eine Themen-Legende. Am Handy nimmt die Filterleiste ein Drittel des Bildschirms ein, der Projektinhaber nutzt sie nicht und will immer dieselbe Ansicht. Seit die Themen-Wolken beschriftet sind, ist die Legende doppelt. Umgesetzt in PR #49.

## Entscheidung

- Keine Filterleiste und keine Legende. Der Graph zeigt immer Notizen, Agent-Wissen und Entitäten, Themen als beschriftete Wolken.
- Zwei kleine Knöpfe: Neu laden und Ansicht zentrieren.
- Antippen hebt nur tatsächlich zusammenhängende Knoten hervor (höchstens zwei Schritte, nicht über Hub-Entitäten oder schwache `similar`-Ketten), damit nicht fast der ganze Graph leuchtet.

## Konsequenzen

- Die Webapp wird einfacher; die REST-Parameter von `/graph` (Ebenen, Ordner, Tags, Zeit) bleiben für API und spätere Clients bestehen.
- Wer filtern will, nutzt Suche und Ordneransicht. Kommt der Bedarf zurück, eher als ausklappbares Menü als als feste Leiste.
- Spec §14 angepasst.
