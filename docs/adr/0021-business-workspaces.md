# 0021: Blossom Business: Workspaces, Memberships und mehrere Login-Methoden

- Status: vorgeschlagen
- Datum: 2026-12-11

Herkunft: von Claude (KI-Agent) nach Vorgaben und Entscheidungen von Jakob verfasst; Umsetzer starten bei B0 (siehe business-spec.md, „Einstieg für Umsetzer“).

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
