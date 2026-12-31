# 0008: Entitäten formen Themen, Besitzer-Thema in der Mitte

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Die Themen-Cluster (ADR 0006) entstehen nur aus `similar`-Kanten. Entitäten, die Agenten oder der Projektinhaber gezielt setzen (Blossom, Netzwerk, Star Citizen …), wirkten nur auf den Namen des Themas. Kleine Themen mit ein, zwei Einträgen, die einem großen Thema leicht ähneln, verschwanden darin: Auf dem Pi schluckte die Blossom-Wolke des Projektinhabers persönliche Einträge und Star Citizen. Außerdem hatte das Thema des Besitzers keinen festen Platz.

## Entscheidung

- `mentions`-Kanten gehen mit Gewicht 1,0 (so stark wie die engste gespreizte Ähnlichkeit) in Louvain ein. Entitäten werden damit selbst Mitglieder ihres Themas statt es nur nachträglich zu übernehmen.
- Ein Thema darf nach einer Entität heißen, die nur einmal erwähnt wird, wenn es nur einen Eintrag hat; bei Gleichstand gewinnt die Entität mit mehr Kanten.
- `/graph` markiert das Thema, das nach dem Besitzer heißt (voller Name oder Vorname aus dem Google-Konto), mit `center: true`. Das Layout legt es in die Mitte, die übrigen Themen im Ring oder auf der Kugel darum.

## Konsequenzen

- Gesetzte Entitäten steuern die Wolken sichtbar; eine falsch gesetzte Hub-Entität (z. B. „Alex“ an jedem Eintrag) zieht aber auch alles zusammen. Die MCP-Hinweise (PR #51) lenken Agenten deshalb auf Themen-Entitäten.
- Mindestgröße 3 bleibt; ein Eintrag mit zwei Entitäten reicht dafür.
- Spec §14 angepasst.
