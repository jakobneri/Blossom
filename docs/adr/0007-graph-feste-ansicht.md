# 0007: Graph als feste Ansicht ohne Filter

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Die Spec sah im 3D-Graph ein- und ausblendbare Ebenen sowie Filter nach Ordner, Tag, Zeit und Herkunft vor, dazu „Farbe nach Typ oder Thema“ und eine Themen-Legende. Am Handy nimmt die Filterleiste ein Drittel des Bildschirms ein, Jakob nutzt sie nicht und will immer dieselbe Ansicht. Seit die Themen-Wolken beschriftet sind, ist die Legende doppelt.

## Entscheidung

- Keine Filterleiste und keine Legende. Der Graph zeigt immer Notizen, Agent-Wissen und Entitäten, Themen als beschriftete Wolken.
- Ein kleiner Neu-laden-Knopf oben rechts.
- Antippen hebt verwandte Knoten hervor: direkte Nachbarn immer, zweiter Schritt nur über Knoten unterhalb der Hub-Grenze (90. Perzentil des Grads, mindestens 8) und nur über Kanten, die keine schwachen `similar`-Kanten sind (unter dem Median).

## Konsequenzen

- Die Webapp wird einfacher; die REST-Parameter von `/graph` (Ebenen, Ordner, Tags, Zeit) bleiben für API und spätere Clients bestehen.
- Wer filtern will, nutzt Suche und Ordneransicht. Kommt der Bedarf zurück, eher als ausklappbares Menü als als feste Leiste.
- Spec §14 angepasst.
