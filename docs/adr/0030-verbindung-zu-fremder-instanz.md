# 0030: Verbindung zu einer fremden Instanz (Modell B)

- Status: angenommen
- Datum: 2026-12-24

Baut auf [ADR 0021](0021-business-workspaces.md) auf (Spec §3 Modell B, [Plan B5](../plans/business-b5.md)).

## Kontext

Wer sein Blossom privat hostet, soll ein Team auf der Instanz einer Firma oder von Freunden in der eigenen Oberfläche sehen. Die Daten bleiben dort, nichts wird kopiert (Spec §3).

## Entscheidung

- **Verknüpfung per API-Token statt OAuth.** Der Nutzer legt auf der anderen Instanz einen Token an (am besten ohne Admin-Scope) und trägt Adresse und Token ein. Das ist der kleinste sichere Schritt: kein zweiter Authorization-Server-Ablauf, keine Weiterleitungen. OAuth mit PKCE kann später als bequemerer Weg dazukommen, die Tabelle und die Weiterleitung bleiben gleich. Ein Widerruf geschieht auf der anderen Instanz (Clients) und hier durch Trennen.
- **Tabelle `remote_instance`** (Migration 24): pro Nutzer Name, Adresse, verschlüsselter Token. Nur `https://host[:port]`, ohne Pfad, Zugangsdaten oder Query; je Nutzer höchstens 10, je Adresse eine.
- **Token nie im Klartext in der Datenbank.** ChaCha20-Poly1305 (reine Rust-Kryptographie, RustCrypto), Schlüssel in `<data_dir>/remote.key` (32 Byte, Rechte 0600, beim ersten Start erzeugt). Nutzer-ID und Verbindungs-ID gehen als zusätzliche Daten ein, eine Zeile lässt sich also nicht in eine andere kopieren. Fehlt der Schlüssel nach einer Wiederherstellung, müssen die Verbindungen neu eingetragen werden; der Server sagt das, statt zu stürzen.
- **Weiterleitung statt Kopie.** Eine Anfrage an einen Inhalts-Endpunkt mit `X-Workspace: remote:<id>/<team>` geht mit dem gespeicherten Token an `<Adresse>/api/v1<Pfad>` mit `X-Workspace: <team>`. Kein Cache, keine Replikation. Erlaubt sind nur die Wurzeln `notes`, `folders`, `knowledge`, `entries`, `fields`, `topics`, `rules`, `search`, `entities`, `graph`, `wege`, `maintenance`; nie Konto, Einstellungen, Clients, Import, Teams, Einladungen. Pfade nur aus `[A-Za-z0-9/_.-]` ohne `.`/`..`/leere Segmente, Body höchstens 2 MiB, Antwort höchstens 32 MiB. Weitergegeben werden Methode, Pfad mit Query, Inhaltstyp und Body, nie Cookies oder Header des Aufrufers. Fehler der anderen Seite kommen unverändert durch; nur ein abgelehnter Token (401) wird zu 502, damit die Oberfläche die eigene Sitzung nicht für abgelaufen hält.
- **Nur Nutzer, nie Agenten.** Verbinden, Trennen und Weiterleiten verlangen eine Web- oder Android-Sitzung (mit CSRF-Prüfung bei Cookies). Agent-Verbindungen bekommen 403, auch MCP kennt `remote:` noch nicht. Eine Freigabe je Verbindung für Agenten (Plan B5 Punkt 5) ist ein eigener Schritt mit eigener Prüfung.
- **SSRF-Schutz beim Verbinden, nicht nur beim Eintragen.** Der HTTP-Client nutzt einen eigenen Resolver, der nur öffentliche Adressen durchlässt (IPv4: Sperrliste für Loopback, privat, Link-Local, CGNAT, Multicast, reserviert, 6to4-Relay; IPv6: Erlaubnisliste, nur globales Unicast 2000::/3 ohne Teredo, Dokumentation und 3fff::/20; eingebettetes IPv4 in `::ffff:`, NAT64 und 6to4 wird mitgeprüft). Die geprüften Adressen sind genau die, die verbunden werden, DNS-Rebinding hilft also nicht. Keine Weiterleitungen, kein Proxy aus der Umgebung.
- **Nur Instanz-Admins verbinden.** Verbinden lässt den Server beliebige öffentliche Hosts anfragen; deshalb Scope `admin`. Fehlertexte des HTTP-Clients gehen nur ins Log, der Nutzer sieht „cannot reach the server“. Höchstens 4 Weiterleitungen gleichzeitig. Fremde Antworten kommen nur als `application/json` durch, alles andere als `application/octet-stream` mit `attachment` und `nosniff`.
- **Audit** der eigenen Instanz für Verbinden und Trennen (`remote.link`, `remote.unlink`). Inhalts-Aufrufe protokolliert die andere Instanz unter dem Client des Tokens.

## Nicht Teil dieses Schritts

- `require_sso`, JIT-Anlage, Export beim Verlassen.
- Agenten-Freigabe je Verbindung und `workspace`-Parameter `remote:…` im MCP.
- Code-Graphen über die Verbindung, Oberfläche (Team-Umschalter).
- Der bestehende Import „Blossom-Server“ (ADR 0022) nutzt noch nicht denselben geschützten Client (nur Admins, Token nur im Speicher).

## Folgen

- Neue Abhängigkeit `chacha20poly1305` (ohne Standard-Features), neue Datei `remote.key` im Datenverzeichnis. `deploy/backup/blossom-backup.sh` sichert sie mit in das restic-Repo (Tag `blossom-key`, clientseitig verschlüsselt wie die Datenbank; Schlüssel und Datenbank liegen damit im selben Backup, wer es entschlüsseln kann, liest auch die Tokens); Wiederherstellen steht in `deploy/README.md`. Ohne Schlüssel startet der Server weiter, nur die Verbindungen müssen neu eingetragen werden.
- Tests: Einheiten für Adressprüfung, Pfad-Erlaubnisliste und Verschlüsselung; `crates/blossom-api/tests/remote.rs` mit zwei Instanzen (B auf einem lokalen Port).

## Verknüpfte Konten (Spec §2, Kontoarten)

- Eine Einladung kann `linked` sein (Admin-Wahl beim Erzeugen, Tabelle `invite_linked`, Migration 26). Meldet sich jemand damit neu an, entsteht ein Konto ohne persönlichen Workspace (Tabelle `linked_user`) mit Mitgliedschaft im Team. Sein Privates liegt auf seiner eigenen Instanz. Bestehende Konten behalten ihren persönlichen Bereich, auch wenn sie so eine Einladung annehmen.
- Ein verknüpftes Konto sieht ohne `X-Workspace` nichts: `scoped_actor` ohne Team-Angabe gibt 404, für Nutzer und Agenten. Mit Team-Angabe gilt die Mitgliedschaft wie immer. Die Prüfung kostet auf Instanzen ohne verknüpfte Konten nichts (ein Merker im Speicher, beim Start aus der Datenbank gelesen).
- Offene Kante: Endpunkte, die den persönlichen Workspace voraussetzen und nicht über `WsAuth` laufen (Sperren, Einstellungen), liefern für verknüpfte Konten leere Ergebnisse oder Fehler statt Daten. Es entsteht kein Zugriff auf fremde Daten.

## Agenten-Freigabe je Verbindung (Migration 27)

Ziel: Ein Agent (Claude, Gemini) darf ein Team einer verbundenen Instanz lesen und, wenn der Nutzer es will, dort schreiben. Heute gehen Agenten nicht durch (403).

- **Eigener Agent-Token je Freigabe, nicht der Token des Nutzers.** Beim Freigeben trägt der Nutzer einen zweiten Token der fremden Instanz ein, der dort als Agent-Verbindung angelegt ist. So gelten dort `agent_write`, Agentenrechte, Sichtbarkeit und Sperren, und das Audit der anderen Seite zeigt den Agenten. Tabelle `remote_agent_grant (client_id, remote_id, workspace_slug, token_enc, created_at)`, Token verschlüsselt wie bisher mit Nutzer, Client und Verbindung als zusätzliche Daten. Ohne eigenen Token gibt es keine Freigabe; ein reiner Lese-Modus mit dem Nutzer-Token entfällt, weil dort Agent und Nutzer nicht zu unterscheiden wären.
- **Standard verboten.** Freigabe nur durch den Nutzer (Web oder Android), je Agent-Client, Verbindung und Team. Sie verfällt beim Trennen der Verbindung und beim Widerruf der Agent-Verbindung (Löschen der Zeilen im selben Schritt).
- **Keine generische Weiterleitung für Agenten.** Feste MCP-Tools mit festem Pfad und fester Methode je Tool (Suchen, Lesen, Notiz oder Wissen anlegen, Ändern mit `version`), jeweils mit dem optionalen `workspace = "remote:<id>/<team>"`. `list_workspaces` nennt nur freigegebene Verbindungen und enthält nie Adressen oder Tokens.
- **Fremde Inhalte sind Daten.** Antworten aus verbundenen Teams werden wie `source=import` gekennzeichnet (mit Herkunft), die Antwortgröße für Agenten ist klein begrenzt (nur Seiten mit wenigen Einträgen, keine Anhänge).
- **Eigenes Audit hier** je Agent-Aufruf an eine fremde Instanz (`remote.agent.call` mit Client, Verbindung, Werkzeug), zusätzlich zum Audit dort.
- **Kein Übertrag zwischen Instanzen durch Agenten.** Kein Tool kopiert oder verschiebt Einträge zwischen persönlichem Bereich oder lokalen Teams und einer fremden Instanz (wie `share_entry` bleibt das Nutzern vorbehalten).

Umsetzung (Abweichungen und Ergänzungen zum Plan, nach der Prüfung):

- Beim Freigeben muss der Token auf der fremden Instanz ein Agent-Client sein: `GET /clients/me/rights` meldet dafür neu das Feld `kind` (`agent`, `web`, `android`); ein Nutzer-Token oder eine ältere Instanz ohne das Feld wird abgelehnt. Das Team muss in `GET /workspaces` des Agent-Tokens stehen, der Slug wird fest je Freigabe gespeichert.
- REST: `GET /clients/{id}/remote-grants`, `PUT` und `DELETE /clients/{id}/remote-grants/{remote}` (nur Nutzer). MCP: `list_workspaces` nennt freigegebene Verbindungen als `kind: remote` mit `id = remote:<id>/<team>` (ohne Adresse, ohne Token); vier feste Tools `remote_search`, `remote_get_note`, `remote_create_note`, `remote_update_note`. Scopes (`notes:read`/`notes:write`) und Rechte (`read`/`save`) des Agenten gelten auch hier.
- Antworten sind `{source: remote, origin, notice, data}`, höchstens 64 KiB; Titel, Text und Tags sind begrenzt. Höchstens zwei gleichzeitige Aufrufe je Agent-Client, dazu die vier der Verbindung insgesamt. Lokales Audit `remote.agent.call` je Aufruf, `remote.agent.grant` und `remote.agent.revoke`.
- Freigaben verschwinden beim Trennen der Verbindung und beim Widerruf des Agent-Clients.
- Die Oberfläche muss beim Freigeben sagen: Der Agent liest dann dort und kann dort schreiben (wenn das Team es erlaubt), und kann Inhalte aus anderen Workspaces in zwei Schritten dorthin bringen, auch wenn es kein Werkzeug für das Übertragen gibt.
