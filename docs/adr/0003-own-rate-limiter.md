# 0003: Eigener Rate-Limiter statt `tower-governor`

- Status: angenommen
- Datum: 2026-12-07

## Kontext

Spec §11 nannte `tower-governor` für Rate-Limits pro Client und IP. Das zieht `governor` mit `dashmap`, `quanta` und weiteren Abhängigkeiten nach sich, bringt eigene Key-Extraktoren mit und braucht für das Aufräumen alter Einträge einen periodischen Task. Blossom hat einen Nutzer und wenige Clients; Effizienz und wenige Abhängigkeiten sind Kernziel.

## Entscheidung

Ein eigener Token-Bucket in `blossom-api::harden` (rund 100 Zeilen, nur `std`): eine `HashMap` hinter einem `Mutex`, Nachfüllen beim Zugriff, Aufräumen nur wenn die Tabelle wächst. Zwei Klassen: allgemein pro Client-Token oder IP (Default 600/min), Anmeldung (`/oauth/*`, Session) pro IP (Default 30/min). Hinter Tunnel oder Proxy kommt die Client-IP aus einem konfigurierten Header (`server.client_ip_header`). Dieselbe Middleware setzt die Sicherheits-Header.

## Konsequenzen

- Keine neue Abhängigkeit, kein Hintergrund-Task, Speicher begrenzt.
- Limits nur pro Prozess (reicht: ein Binary).
- Spec §11 angepasst.
