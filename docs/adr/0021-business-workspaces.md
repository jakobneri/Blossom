# 0021: Blossom Business: Workspaces, Memberships und mehrere Login-Methoden

- Status: angenommen (B0 umgesetzt, 2026-12-21)
- Datum: 2026-12-11

Herkunft: von Claude (KI-Agent) nach Vorgaben und Entscheidungen des Projektinhabers verfasst; Umsetzer starten bei B0 (siehe business-spec.md, „Einstieg für Umsetzer“).

## Kontext

Private Konten sollen sich mit einem Business-/Team-Tenant verbinden können, ohne dass Privates sichtbar wird. Zusätzlich reicht Google als einzige Login-Methode nicht mehr (siehe ADR 0020 für lokale Konten und Browser-Setup). Die Spec (§7, §11) sieht nur `owner_id` und eine spätere ACL vor.

## Entscheidung

Volltext und Begründung: [business-spec.md](../business-spec.md). Kurz:

1. **Workspace statt Besitzer:** `owner_id` wird `workspace_id`. Jeder User hat einen persönlichen Workspace und beliebig viele Memberships in Team-Workspaces (Rollen guest, member, admin, owner). Ein Login für alles.
2. **Privat bleibt privat:** Kein Admin liest persönliche Workspaces oder `visibility=private`-Inhalte. Übertrag zwischen Workspaces nur als bewusste Aktion (Kopie mit Herkunft), keine gemeinsamen Entitäten.
3. **Isolation:** eine SQLite-Datei pro Instanz, Zugriff in `blossom-service` ausschließlich über `WorkspaceCtx`. Von extern (eigene private Instanz) verknüpfte Konten erhalten im Team **keinen** persönlichen Workspace, ihr Privates bleibt in der eigenen Instanz. Nur-Team-Konten erhalten einen persönlichen Workspace in derselben DB.
   Ein Account kann mehrere Teams anbinden (mehrere Memberships bzw. mehrere entfernte Verknüpfungen), Teams sind untereinander getrennt.
   Teams legen nur Server-Owner bzw. Instanz-Admins an (beliebig viele); der Ersteller wird Team-Owner. Instanz-Rolle und Team-Rolle sind getrennt.
4. **Agenten:** Tokens werden pro Workspace freigegeben (`agent_grant`), MCP-Tools erhalten einen optionalen `workspace`-Parameter. Team-Policy `agent_write` (on, review, off); Übertrag privat → Team nur als Vorschlag mit Bestätigung.
5. **Auth:** `AuthProvider`-Trait, mehrere Identitäten pro User. Reihenfolge: lokal + Passkeys, generisches OIDC, GitHub-Adapter; Google bleibt. Kein SAML/SCIM/LDAP/Magic-Link vorerst. Verknüpfung nur aus eingeloggter Session.
6. **Betrieb:** Self-Hosting und Hosted-Tenant, erst Modell A (eine Instanz), später Modell B (Verbindung zu entfernter Instanz). Keine harte Teamgrößen-Grenze.
7. **Migration:** Beim Start bekommt jeder Bestandsnutzer einen persönlichen Workspace, `owner_id` wird umgeschrieben, `google_sub` wandert nach `identity`.

## Konsequenzen

- CLAUDE.md-Leitplanke „jede Tabelle hat `owner_id`“ wird zu „`workspace_id`“; Spec §7 und §11 beim Umsetzen von B0 anpassen.
- Mehr Auth-Code und ein Risiko für Datenlecks zwischen Workspaces: Leck-Tests und ein erzwungener `WorkspaceCtx` sind Pflicht in B0.
- Effizienz-Budget (Spec §6) darf im Single-User-Betrieb nicht schlechter werden; Messung in B0.
- Umsetzung in Phasen B0 bis B5 (siehe business-spec.md §11).

## Umsetzung B0 (Abweichungen von der Spec)

- Der persönliche Workspace trägt **dieselbe ID wie der Nutzer**. Die Spalten `owner_id` der Inhaltstabellen enthalten damit schon die `workspace_id`; es wird nichts umgeschrieben und nichts umbenannt. `owner_id` bedeutet ab Migration 13 „Workspace“.
- Die Fremdschlüssel `owner_id → user(id)` bleiben vorerst. Mit den Team-Workspaces (B3) müssen sie durch eine Tabellen-Neuanlage auf `workspace(id)` zeigen; das gehört in die Migration von B3.
- `user.google_sub` wird nicht mehr gelesen, Google-Logins laufen über `identity` (Provider `google`). Die Spalte bleibt bis zur Neuanlage der Tabelle `user` stehen.
- `Service::workspace_ctx` prüft die Membership und liefert `WorkspaceCtx`; ein fremder Workspace ist `NotFound`. Die bestehenden Service-Methoden filtern weiter über `actor.workspace_id()`. Sie auf `WorkspaceCtx` umzustellen ist Teil von B3, sobald es mehr als einen Workspace pro Nutzer gibt.

## Umsetzung B3a/B3b (Teams im Server)

- Migration 14 stellt die Fremdschlüssel `owner_id` der Inhaltstabellen (note, folder, knowledge, chunk, entity, edge, tag, note_tag, revision, audit, import_job, import_map, code_graph, code_node, code_edge) von `user` auf `workspace` um. Das geschieht über `writable_schema` (nur der Text der FK-Klausel ändert sich, keine Zeile), wie in der SQLite-Doku für inhaltsneutrale Schemaänderungen beschrieben. `client`, `oauth_*`, `web_session`, `user_settings` und `credential` gehören einem Nutzer und behalten den FK auf `user`.
- Teams legen nur Instanz-Admins an (`user.role = admin`). Der Ersteller wird Owner. Mitglieder sind bestehende Konten der Instanz (Hinzufügen per E-Mail); Einladungslinks folgen.
- Rollen: guest liest, member schreibt Notizen und Wissen, admin und owner verwalten Mitglieder und behalten den Scope `admin`. Ein Team braucht immer mindestens einen Owner. Admins dürfen keine Owner anlegen oder ändern.
- Workspace-Wahl: Header `X-Workspace` (ID oder Slug) bei den Inhalts-Endpunkten (Notizen, Ordner, Wissen, Graph, Suche, Code-Graphen, Wartung, Import). `Service::scoped_actor` prüft die Membership und setzt `owner_id` auf den Workspace; die bestehende Fachlogik arbeitet unverändert darin. Fremde Workspaces sind 404. Einstellungen, Statistik, Audit und Clients bleiben persönlich.
- Noch offen in B3: `visibility = private` für einzelne Notizen im Team (F5), Einladungslinks, Teilen/Verschieben zwischen Workspaces (B4), Team-Standard für Einstellungen.

## Umsetzung B3c (Einladungen)

- Tabelle `invite` (Migration 20): Token nur als SHA-256-Hash, Rolle guest, member oder admin, optional an eine E-Mail gebunden, 1 bis 30 Tage gültig, einmal benutzbar. Admin-Einladungen erzeugen nur Owner.
- Beitritt mit bestehendem Konto per `accept` (eingeloggt) oder ohne Konto per `signup`, das ein lokales Konto mit eigenem persönlichen Workspace anlegt. Kein Verknüpfen über die E-Mail (Account-Takeover, Spec §9). `signup` braucht den lokalen Login der Instanz.
- Mit dem Ende-zu-Ende-Test `crates/blossom-api/tests/teams.rs` (Setup, Team, Link, zweites Konto, Isolation) und einem Lauf gegen das echte Binary geprüft.

## Umsetzung B4 (Agenten im Team)

- Migration 21: `agent_grant` (Verbindung, Team) und `workspace_policy` (`agent_write` on oder off, Standard on). Bewusst keine Spalte per `ALTER TABLE`, damit die Migration wiederholbar bleibt.
- Gleiche Stelle für REST und MCP: `Service::scoped_actor`. Agent-Verbindungen (`Source::Agent`) kommen nur mit Freigabe in ein Team, sonst 404; bei `agent_write = off` bleiben nur Lese-Scopes. Nutzer sind davon nicht betroffen.
- MCP: Tool `list_workspaces`, optionaler Parameter `workspace` an allen Inhalts-Tools (nicht an den Einstellungen, die persönlich bleiben). Der Tool-Text sagt dem Modell, Workspaces nie zu vermischen.
- Teilen (Migration 22, `share_link`): `POST /workspaces/{from}/share` kopiert oder verschiebt Notizen und Wissen zwischen Workspaces. Nur Nutzer, mit Herkunftsvermerk.
- Entscheidung zu F5 (Projektinhaber, 24.12.: „Teilen statt Sichtbarkeit“): Statt `visibility = private` pro Eintrag im Team „privat bleibt im persönlichen Workspace, geteilt wird bewusst“. Das gibt denselben Nutzen (Entwurf privat, dann veröffentlichen), ohne Filter an über 30 Lese-Stellen, an denen ein Fehler Privates preisgäbe. Ein Admin sieht dadurch nie Privates, weil es nie im Team liegt. Würde das später geändert, wäre es eine eigene Etappe mit Leck-Audit.
- Abweichung von der Spec (§7 F7): Die Policy `review` (Agent legt nur Vorschläge an, Mensch bestätigt) ist noch nicht gebaut; es gibt `on` und `off`. `review` folgt mit privat zu Team teilen.

## Umsetzung B4: Agenten im Team

- Direktes Schreiben einer freigegebenen Verbindung ins Team (Spec §8, `agent_write = on`) ist gebaut. Die Richtlinie kennt nur `on` und `off`; `review` (Vorschläge statt Schreiben) folgt später. Die Oberfläche muss beim Freigeben sagen, dass die Verbindung beides sieht und schreibt.
- Übertragen von Einträgen zwischen Workspaces (Teilen: kopieren oder verschieben, Spec F7) ist Nutzern vorbehalten: `share_entry` lehnt Agenten ab und es gibt kein MCP-Tool dafür. Agenten dürfen Übertragungen erst vorschlagen, wenn es Vorschläge gibt (Folge-PR); ein Mensch bestätigt. Restrisiko: Eine freigegebene Verbindung kann Inhalte lesen und mit eigenem Aufruf im Team neu anlegen. Das deckt die Freigabe ab, ist aber kein Übertragen mit Herkunft.
- Team-Verwaltung (Mitglieder, Einladungen, Teams anlegen) ist Nutzern vorbehalten (`UserOnly`); Agenten behalten im Team nie den Scope `admin`.
- Teilen übernimmt die Kennzeichnung `import` bei Notizen. Freigaben verfallen mit dem Widerruf der Verbindung.
## Umsetzung B1/B5 (Passkeys)

- Weg A aus `docs/plans/business-b5.md`: nur ES256, eigener kleiner Prüfer auf `p256` (reine Rust-Kryptographie), kein `openssl`, kein `webauthn-rs`. Einzige neue Abhängigkeit ist `p256`. Migration 23 (`passkey`).
- Sicherheitskritischer Eigenbau (CBOR-Leser, Prüfung): Tests mit simuliertem Authenticator (Registrierung, Anmeldung, falsche Challenge, Origin, RP-ID, Typ, Signatur, manipulierte Daten, Replay, Zähler, fremde Challenge, abgelaufene und unbekannte IDs). Ein Test mit echten Geräten steht aus.
- Passkeys sind nur ein Login-Faktor; Registrieren nur aus eingeloggter Sitzung.
- Nutzerverifikation ist Pflicht (`userVerification: required`, UV-Flag wird geprüft), weil der Passkey das Passwort ersetzt. Offene Challenges: getrennte Grenze je Art (Anmeldung, Registrierung), beim Überlauf fällt die älteste weg.
- Bekannte Grenze: Ein Passkey lässt sich mit der laufenden Sitzung registrieren. Wer ein Sitzungs-Cookie stiehlt, kann sich so dauerhaften Zugang anlegen. Folgearbeit: frische Anmeldung oder Passwort vor dem Registrieren verlangen.

## Umsetzung B5 (Verbindung zu fremder Instanz)

- Siehe [ADR 0030](0030-verbindung-zu-fremder-instanz.md): Verknüpfung per Token, verschlüsselt gespeichert, Weiterleitung per `X-Workspace: remote:<id>/<team>`, SSRF-Schutz beim Verbinden, nur für Nutzer. Abweichung von Plan B5: erst Token statt OAuth.
## Umsetzung F7: Vorschläge statt Übertragen durch Agenten

- Migration 25 (`share_proposal`). Ein Agent legt mit `propose_share` einen Vorschlag an (Titel, Namen und Agent als Momentaufnahme); übertragen wird erst beim Übernehmen durch den Nutzer, über denselben Weg wie `share_entry` (Herkunft, Audit). Vorschläge sehen und entscheiden nur Nutzer. Höchstens 50 offene je Nutzer.
- Der Titel im Vorschlag stammt vom Agenten und wird nur angezeigt. Restrisiko bleibt: Eine freigegebene Verbindung kann Inhalte weiterhin lesen und im Team neu anlegen (Freigabe = Zustimmung, siehe oben).
