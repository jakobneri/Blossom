# Blossom Business – Spec-Entwurf v0.1

Status: Entscheidungen F1 bis F10 getroffen (2026-12-11), ADR 0021, Auth-Liste gekürzt (kein Magic-Link, kein SAML/SCIM/LDAP). Baut auf `blossom-spec.md` v1.x auf (D8 Notizen/Agent-Wissen, D10 Login, D14 Multi-User-Vorbereitung, §11 Auth). Kein Code. Entscheidungen stehen in Abschnitt 12.

> **Herkunft:** Diese Spec wurde von Claude (KI-Agent) nach den Anweisungen und Entscheidungen des Projektinhabers erarbeitet und geschrieben. Sie ist ein Entwurf ohne Code; die Umsetzung übernehmen Entwickler. Maßgeblich sind die Entscheidungen in Abschnitt 12 und ADR 0021.

## Einstieg für Umsetzer

1. Lesen: dieses Dokument, [ADR 0021](adr/0021-business-workspaces.md), [ADR 0020](adr/0020-browser-setup-und-lokales-konto.md) (Browser-Setup und lokales Konto sind schon umgesetzt) und `docs/spec.md` §7 (Datenmodell), §11 (Auth), §12 ff.
2. Beginn: **Phase B0** (Abschnitt 11): Migration `owner_id` → `workspace_id`, Tabellen `workspace`, `identity`, `WorkspaceCtx`, Leck-Tests. Ohne sichtbaren Funktionsunterschied; danach B1 usw.
3. Relevanter Code: `crates/blossom-store` (`migrate.rs`, `repo*.rs`: Schema und Queries), `crates/blossom-service` (alle Fachlogik, `users.rs`, `session.rs`, `tokens.rs`, `oauth.rs`, `setup.rs`; hier gehört `WorkspaceCtx` hin), `crates/blossom-auth` (Login-Methoden, OAuth-AS; hier kommt der `AuthProvider`-Trait hin), `crates/blossom-mcp` und `crates/blossom-api` (nur dünne Handler, neuer `workspace`-Parameter bzw. Pfad `/api/v1/w/{slug}/…`), `web/` und `android/` (Umschalter, Admin-UI).
4. Regeln aus `CLAUDE.md` gelten unverändert (ein Binary, Effizienz-Budget, Logik nur in `blossom-service`, UUIDv7, Revision + Audit bei Schreibzugriffen). Abweichungen von dieser Spec per ADR und mit Spec-Anpassung im selben PR.
5. Offen und beim Umsetzen zu klären: DB-pro-Workspace für Hosted (heute nicht vorgesehen), genaue Quoten im Hosted-Betrieb, Lizenz-Aufteilung (F9).

## 1. Ziel

Ein privater Blossom-Account kann sich mit einem Business-/Team-Tenant verbinden. Er behält sein privates Gedächtnis unverändert und bekommt zusätzlich einen oder mehrere geteilte Bereiche. Agenten (Claude, Gemini, …) arbeiten pro Verbindung nur in den Bereichen, die der Nutzer freigibt.

Leitsätze:

1. **Privat bleibt privat.** Kein Admin, kein Tenant-Betreiber sieht je den persönlichen Bereich. Es fließt nichts automatisch nach „Business“, nur durch bewusste Aktion.
2. **Ein Account, mehrere Workspaces.** Kein zweites Login für die Firma.
3. **Gleiches Binary.** Business ist ein Modus von `blossomd`, kein zweites Produkt. Single-User-Self-Hosting bleibt der einfache Standardfall.
4. **Effizienz bleibt Maßstab.** Kein Mehrverbrauch im Single-User-Betrieb (D5).

## 2. Begriffe

| Begriff | Bedeutung |
|---|---|
| **User** | Eine Person. Hat Identitäten (Login-Methoden). Hat auf einer Instanz einen persönlichen Workspace, **außer** sie ist von extern (eigene private Instanz) mit dem Team verknüpft (siehe „Kontoarten“). |
| **Workspace** | Datenraum mit eigenem Graph, Notizen, Agent-Wissen, Entitäten, Einstellungen. Art `personal` oder `team`. Technisch ein Wert `workspace_id` auf jeder Zeile, keine eigene Datei: alle Workspaces einer Instanz liegen in **einer** SQLite-DB. |
| **Tenant** | Eine Blossom-Instanz bzw. Organisation, die Team-Workspaces und Mitglieder verwaltet. In einer Instanz gibt es 1..n Team-Workspaces. |
| **Membership** | User ↔ Team-Workspace mit Rolle. |
| **Agent-Verbindung** | Ein OAuth-Client/Token (Claude, Gemini CLI, Android) mit freigegebenen Workspaces und Scopes. |

**Kontoarten (Projektinhaber, 2026-12-11):**

| Kontoart | Wo liegt das Private? | Im Team |
|---|---|---|
| **Verknüpft** (Modell B): Person hat eine eigene private Instanz und verbindet sie mit dem Team | In der eigenen Instanz, nie auf dem Team-Server | Nur Mitgliedschaft im Team-Workspace. **Kein persönlicher Workspace auf der Team-Instanz.** `visibility=private` (F5) gilt weiter für einzelne Notizen im Team-Workspace. |
| **Nur-Team** (Modell A): Konto existiert nur auf der Team-Instanz, keine private Instanz angebunden | Auf der Team-Instanz, als `personal`-Workspace **in derselben DB-Datei** | Mitgliedschaft plus eigener persönlicher Workspace, für Admins unsichtbar |

**Mehrere Teams:** Ein Account kann beliebig viele Teams anbinden. Auf einer Instanz sind das mehrere Memberships (Team-Workspaces); eine private Instanz kann sich zusätzlich mit mehreren entfernten Team-Instanzen verknüpfen (je Verknüpfung ein eigener OAuth-Client samt Token, getrennt widerrufbar). Jeder Team-Workspace bleibt für sich: eigener Graph, eigene Policy, eigene Agent-Freigaben, keine Verbindung zwischen Teams (Übertrag nur per bewusster Aktion wie in §5). Der Umschalter listet persönlichen Workspace und alle Teams; „Alle meine Workspaces“ in der Suche deckt alle ab.

Die Person wechselt zwischen beiden Welten über den Workspace-Umschalter; bei „Verknüpft“ zeigt der Client den entfernten Team-Workspace neben dem lokalen persönlichen.

## 3. Betriebsmodelle

| Modell | Beschreibung | Phase |
|---|---|---|
| **A. Eine Instanz, mehrere Workspaces** | Persönliche und Team-Workspaces liegen in derselben `blossomd`-Instanz. Team lädt Mitglieder per Link/E-Mail ein; deren Konten existieren auf dieser Instanz. Passt für „der Projektinhaber hostet für sich + Freunde/Firma“ und für Firmen, die selbst hosten. | **v1 von Business** |
| **B. Verbinden mit fremder Instanz (Föderation light)** | Mein privates Blossom (z. B. Pi zuhause) verbindet sich als OAuth-Client mit der Instanz der Firma. Der Firmen-Workspace erscheint in meiner Webapp/App und in meinem MCP als zusätzlicher, **entfernter** Workspace. Daten bleiben bei der Firma, es wird nichts repliziert. Privates verlässt meinen Server nie. | später (B5) |

Empfehlung: erst A sauber bauen (alles Weitere hängt am Workspace-Modell), B danach als dünne Schicht darauf. Hosted-Angebot (Blossom-Cloud) ist ein reiner Betriebsfall von A, siehe Frage F1.

## 4. Datenmodell

Kern: aus `owner_id` wird **`workspace_id`**. Jede Inhaltstabelle (`note`, `folder`, `knowledge`, `entity`, `edge`, `chunk`, `code_graph`, `metric`, `user_settings`, …) gehört genau einem Workspace. Zusätzlich `created_by` (User) für Autorenschaft.

Neue/geänderte Tabellen:

| Tabelle | Felder (Auszug) |
|---|---|
| `user` | id, email, name, instance_role (owner/admin/user), status (active/disabled), created_at. `google_sub` entfällt hier (→ `identity`). |
| `identity` | id, user_id, provider_id, subject, email, email_verified, created_at. Unique (provider_id, subject). |
| `auth_provider` | id, kind (local/passkey/oidc/github), name, issuer, client_id, secret_ref, domain_hint, enabled, scope (instance/workspace) |
| `credential` | id, user_id, kind (password/passkey/totp), hash/public_key, created_at (nur lokale Methoden) |
| `workspace` | id, kind (personal/team), name, slug, owner_user_id (nur personal), settings (TOML), created_at |
| `membership` | workspace_id, user_id, role (owner/admin/member/guest), status (invited/active/suspended), joined_at |
| `invite` | id, workspace_id, email/domain, role, token_hash, expires_at, used_by |
| `workspace_policy` | workspace_id, require_sso, allowed_providers, agent_write (on/off/review), allowed_agent_clients, retention_days, allow_export |
| `agent_grant` | client_id, user_id, workspace_id, scopes, is_default | Freigabe einer Agent-Verbindung für Workspaces |
| `share_link` | id, src_workspace, src_id, dst_workspace, dst_id, mode (copy/move), by_user, ts | Herkunft geteilter Inhalte |

Inhaltstabellen bekommen zusätzlich **`visibility`**: `team` (Standard im Team-Workspace) oder `private` (nur Autor, auch im Team-Workspace). Persönlicher Workspace: immer nur Besitzer.

**Migration (Single-User → Business-fähig):** Beim ersten Start der neuen Version bekommt jeder bestehende User einen `personal`-Workspace; `owner_id` wird auf dessen ID umgeschrieben, `google_sub` wandert in `identity` (Provider `google`). Keine Funktionsänderung für Bestandsinstallationen. Bei verknüpften Konten (Modell B) wird auf der Team-Instanz **kein** `personal`-Workspace angelegt. Ein ADR dokumentiert, dass „owner_id“ aus CLAUDE.md zu „workspace_id“ wird.

**Isolation:** Eine SQLite-Datei pro Instanz (entschieden, der Projektinhaber 2026-12-11; auch der persönliche Workspace eines Nur-Team-Kontos liegt darin), alle Queries laufen über einen `WorkspaceCtx` in `blossom-service`, der `workspace_id` zwingend setzt (kein SQL ohne Ctx; Tests prüfen Leckfreiheit). Alternative DB-pro-Workspace siehe F4.

## 5. Was ist privat, was geteilt

| Objekt | Persönlicher Workspace | Team-Workspace |
|---|---|---|
| Notizen, Ordner | nur ich | `team` oder `private` je Notiz; Ordner-ACL später |
| Agent-Wissen | nur ich | Team-Wissen (alle Mitglieder lesen; Schreiben je nach Rolle/Policy) |
| Entitäten, Kanten, Graph | eigener Graph | eigener Graph pro Workspace |
| Einstellungen (Graph, Farben) | persönlich | Team-Standard, Mitglied darf persönlich überschreiben |
| Metriken/Statistik | nur ich | Admin sieht aggregierte Team-Nutzung, nie Inhalte privater Notizen |
| Code-Graphen | persönlich | pro Team-Workspace |

**Zwischen Workspaces:** keine automatische Verknüpfung, keine gemeinsamen Entitäten. „Alex“ im privaten Graph und „Alex“ im Firmen-Graph sind getrennte Knoten. Übertrag nur per Aktion **„In Team-Workspace teilen“** (Kopie, Standard) oder **„Verschieben“**; die Kopie trägt Herkunft (`share_link`) und kann danach unabhängig bearbeitet werden. Agenten dürfen das nur mit Scope in beiden Workspaces und nie ohne dass die Anfrage vom Nutzer stammt.

**Graph-Ansicht:** Umschalter „Persönlich | Firma X | Beides“. „Beides“ ist eine reine Client-Ansicht (zwei Graphen nebeneinander, Workspace-Farbe/-Badge), keine Zusammenführung. Suche über „alle meine Workspaces“ liefert Treffer mit Workspace-Label.

## 6. Rollen und Rechte (Team-Workspace)

| Recht | guest | member | admin | owner |
|---|---|---|---|---|
| Notizen/Wissen lesen (`team`) | ✓ | ✓ | ✓ | ✓ |
| Eigene Inhalte schreiben | – | ✓ | ✓ | ✓ |
| Fremde Inhalte bearbeiten | – | ✓ (Revision, Undo) | ✓ | ✓ |
| Fremde Inhalte löschen (Soft) | – | eigene | alle | alle |
| Mitglieder, Einladungen, Rollen | – | – | ✓ | ✓ |
| Policy, Auth-Provider, Export | – | – | ✓ | ✓ |
| Workspace löschen, Owner übertragen | – | – | – | ✓ |
| Audit-Log einsehen | – | eigenes | ✓ | ✓ |

**Wer legt Teams an (Projektinhaber, 2026-12-11):** Jeder Server-Owner (Instanz-Owner bzw. -Admin) kann auf seiner Instanz beliebig viele Teams anlegen. Normale Nutzer dürfen das standardmäßig nicht. Wer ein Team anlegt, wird dessen `owner` und lädt von dort aus Mitglieder ein (intern mit Konto auf der Instanz oder extern per Verknüpfung). Instanz-Rolle (`instance_role`: owner/admin/user) ist getrennt von der Team-Rolle; Instanz-Admins sehen Team-Inhalte nicht automatisch, nur Mitglieder.

Nie möglich: Admin liest `private`-Notizen eines Mitglieds oder dessen persönlichen Workspace. Datenschutz-Export (DSGVO) pro User bleibt über dessen eigene Rechte.

## 7. Account verbinden (Ablauf Modell A)

1. Admin lädt per E-Mail oder Link ein (Rolle vorgegeben), optional Domain-Regel („alle @firma.de dürfen als `member` beitreten“).
2. Eingeladene Person meldet sich mit einer beliebigen erlaubten Methode an (Passkey, OIDC, lokal), auch mit ihrem bestehenden privaten Account derselben Instanz.
3. Beitritt bestätigen: Consent-Screen zeigt, **was der Tenant sieht** (Name, E-Mail, Rolle, Aktivität im Team-Workspace) und **was nicht** (alles Persönliche).
4. Membership wird `active`; die Webapp zeigt den Workspace-Umschalter.
5. Verlassen jederzeit: Membership endet, eigene Team-Beiträge bleiben beim Team (Autor bleibt als Name erhalten), Option „meine Beiträge exportieren“. Persönlicher Workspace ist nie betroffen.
6. Admin entfernt Mitglied: sofortiger Entzug aller Agent-Tokens für diesen Workspace; `private`-Notizen des Mitglieds im Team-Workspace werden dem Mitglied als Export angeboten, danach nach Frist gelöscht.

## 8. Agenten und Tokens

- **Token ist nie global.** Beim OAuth-Consent wählt der Nutzer, welche Workspaces die Verbindung sehen darf (Standard: nur persönlich) und Scopes je Workspace (`notes:read` … wie §11, jetzt pro Workspace). Ergebnis in `agent_grant`.
- **MCP-Endpoint bleibt `/mcp`.** Jedes Tool bekommt optional `workspace` (Slug). Ohne Angabe gilt der Default-Workspace der Verbindung. `list_workspaces` listet nur freigegebene. Antworten nennen den Workspace.
- **Schreibzugriffe** wie bisher: `revision` + `audit` (jetzt mit `workspace_id`, `user_id`, `client_id`), Soft-Delete, Optimistic Locking. Team-Policy `agent_write`: `on`, `review` (Agent-Änderungen landen als Vorschlag, Mitglied/Admin bestätigt) oder `off`.
- **Client-Allowlist** pro Team-Workspace (z. B. nur Claude + eigene Android-App), sonst jeder per DCR registrierte Client.
- **Prompt-Injection:** Inhalte anderer Mitglieder und alles mit `source=import` werden in MCP-Antworten als Daten gekennzeichnet (mit Autor), nie als Anweisungen.
- **Cross-Workspace-Schutz:** Ein Agent mit Zugriff auf beide Workspaces darf nie in einem Schritt privat → Team kopieren, ohne dass der Nutzer es in der Anfrage verlangt hat. Tool `share_to_workspace` verlangt eigenen Scope und löst in der App eine Bestätigung aus (Empfehlung, siehe F7).
- **Threads:** Gespräche im Team mit Agenten auf Ruf, Besitzer zahlt und bestätigt fremde Rufe (ADR 0031).
- **Token-Lebensdauer** wie bisher; Widerruf pro Workspace möglich, ohne die Verbindung ganz zu trennen.

## 9. Auth-Methoden (nicht mehr nur Google)

Abstraktion: `AuthProvider`-Trait in `blossom-auth`. Ein User hat beliebig viele Identitäten; Login löst `(provider, subject)` → `user` auf.

| Methode | Zweck | Priorität |
|---|---|---|
| **Lokales Konto** (E-Mail + Passwort, argon2id) + optional TOTP | Self-Hosting ohne externen Dienst | B1 |
| **Passkeys (WebAuthn)** | Passwortlos, ohne Drittanbieter, gut für Android/Web | B1 |
| **Generisches OIDC** (Discovery per Issuer-URL, PKCE) | Deckt Google, Microsoft Entra, Authentik, Keycloak, Okta, Zitadel ab | B2 |
| **GitHub** (OAuth2-Adapter, kein OIDC) | Entwickler-Teams | B2 |

Regeln:
- **Erstsetup-Wizard (Browser):** Beim ersten Start druckt `blossomd` einen einmaligen Setup-Link/Token ins Log. Der Wizard läuft im Browser (Umsetzung im Setup-/Docker-Thread) und fragt zwei Dinge:
  1. **Login-Methode des Admins:** lokal, Passkey, Google, generisches OIDC oder GitHub. Der Wizard führt durch die Einrichtung der gewählten Methode (z. B. bei Google: Client-ID/Secret eintragen und Redirect-URL anzeigen; bei OIDC: Issuer-URL, Discovery-Test). Wer nur Google will, wird dadurch einmal komplett geführt und hat danach nichts weiter zu tun.
  2. **Erlaubte Methoden für Accounts** (im Business-Modus: für das Team, entspricht `workspace_policy.allowed_providers`).
  Mindestens eine Methode ist Pflicht (der Wizard schließt erst ab, wenn ein Test-Login der Admin-Methode geklappt hat, damit niemand sich aussperrt). Weitere Methoden lassen sich jederzeit später in der Admin-UI ergänzen oder ändern. Kein Google-Zwang, keine Client-Secrets nötig.
- **Provider-Konfiguration** in `config.toml`/Admin-UI; Secrets weiter nur in `secrets.toml` (0600).
- **Account-Verknüpfung** nur aus eingeloggter Session („Methode hinzufügen“), nie automatisch über gleiche E-Mail (Account-Takeover-Risiko). Ausnahme: Einladung bindet explizit an die eingeladene E-Mail und verlangt `email_verified`.
- **Team-Policy `require_sso`** + `domain_hint`: Beitritt zum Team-Workspace nur, wenn mindestens eine Identität vom Firmen-IdP stammt (z. B. Entra). Private Anmeldemethoden bleiben für den persönlichen Workspace gültig.
- **JIT-Provisionierung** für Firmen-IdP-Nutzer, Rolle `member`, abschaltbar.
- **Android** nutzt weiter Authorization Code + PKCE über Custom Tabs, jetzt mit Provider-Auswahl auf der Loginseite der Instanz, plus Passkey.
- **Web-Session:** unverändert Cookie + CSRF; Workspace-Wechsel ist Client-Zustand, jede API-Anfrage trägt `X-Workspace` bzw. Pfad `/api/v1/w/{slug}/…`, Server prüft Membership.

## 10. REST-API und UI (Skizze)

- Neue Pfade: `/api/v1/workspaces`, `/workspaces/{id}/members`, `/invites`, `/policy`, `/auth/providers`, `/me/identities`, `/me/grants`.
- Bestehende Pfade bleiben für den Default-Workspace des Users gültig (Abwärtskompatibilität für Android 0.7).
- Webapp: Workspace-Umschalter oben, Admin-Bereich (Mitglieder, Policy, Provider, Audit), „Teilen“-Aktion in Notiz und Wissen, Consent-Screen mit Workspace-Auswahl.
- Android: zunächst nur Umschalter und Default-Workspace; Team-Verwaltung nur im Web.

## 11. Phasen (Roadmap-Vorschlag B0–B5)

| Phase | Inhalt |
|---|---|
| **B0** | ADR + Migration `owner_id → workspace_id`, `workspace`, `identity`, `WorkspaceCtx`, Leck-Tests. Kein sichtbarer Unterschied. |
| **B1** | Auth-Abstraktion, lokale Konten, Passkeys, Bootstrap-Setup-Link. Google bleibt. |
| **B2** | Generisches OIDC (+ GitHub), Provider-Verwaltung. |
| **B3** | Team-Workspaces: Membership, Rollen, Einladungen, Umschalter, `visibility`. |
| **B4** | Agent-Grants pro Workspace, MCP `workspace`-Parameter, Policy (`agent_write`, Allowlist), Teilen/Verschieben, Audit-Ansicht. |
| **B5** | Verbinden mit entfernter Instanz (Modell B), `require_sso`/JIT, Export/Offboarding. |

## 12. Entscheidungen (Projektinhaber, 2026-12-11)

| # | Frage | Entscheidung |
|---|---|---|
| F1 | Wer betreibt Business? | **Beides**: Self-Hosting und Hosted-Tenant. Datenmodell und Betrieb müssen beides tragen (Hosted bringt AVV/DSGVO, Support, Quoten; eigener Folgeschritt). |
| F2 | Modell A oder B? | **Beides**: A (eine Instanz, mehrere Workspaces) zuerst, B (Verbinden mit entfernter Instanz) als Schicht darauf (B5). |
| F11 | Wer darf Teams anlegen? | **Jeder Server-Owner** (Instanz-Owner/-Admin), beliebig viele; normale Nutzer standardmäßig nicht. Ersteller wird Team-Owner. |
| F3 | Ein Konto oder getrennte? (inkl. mehrere Teams pro Konto möglich) | **Ein Login** (ein User, persönlicher Workspace + Memberships); verknüpfte Konten haben ihren privaten Workspace in der eigenen Instanz, nicht im Team (siehe Kontoarten). |
| F4 | Isolation | **Eine DB pro Instanz** mit `workspace_id`. Von extern verknüpfte Konten bekommen im Team keinen persönlichen Workspace (ihr Privates bleibt in der eigenen Instanz); Nur-Team-Konten bekommen einen in derselben DB. |
| F5 | `visibility=private` im Team | **Ja**, ohne Admin-Zugriff. |
| F6 | ACLs | **Ja**: v1 workspace-weit, mehrere Team-Workspaces statt Gruppen, Ordner-ACLs später. |
| F7 | Agent-Übertrag privat → Team | **Ja**: Agent legt nur Vorschläge an (`review`), Mensch bestätigt. |
| F8 | Auth-Reihenfolge | **Passt**: lokal + Passkeys, dann generisches OIDC, GitHub-Adapter. |
| F9 | Lizenz/Positionierung | **Alles zusammen** in einem Binary unter FSL-1.1-MIT (Projektinhaber, 2026-12-11): Self-Hosting frei, konkurrierende Produkte und Hosting-Dienste ausgeschlossen, das gehostete Blossom Business bleibt exklusiv. Jede Version wird nach 2 Jahren MIT. Keine Aufteilung in Open-Source-Kern und kommerzielle Teile. |
| F10 | Teamgröße | **Nicht limitieren.** Last-Test in B4 liefert Richtwerte für Pi-Klasse, kein hartes Limit im Code. |

Ableitungen: F1 „beides“ heißt, dass Mandantentrennung (`WorkspaceCtx`, Leck-Tests), Quoten pro Workspace (optional, Konfiguration) und Export/Löschung pro Workspace von Anfang an im Modell stecken. F10 „kein Limit“ heißt, dass Skalierungsgrenzen nur dokumentiert, nicht erzwungen werden.

## 13. Risiken

- **Datenleck zwischen Workspaces** (fehlender Filter): `WorkspaceCtx` erzwingen, Property-Tests, kein Roh-SQL im Service.
- **Account-Takeover durch E-Mail-Verknüpfung:** nur explizit aus Session, `email_verified` prüfen.
- **Agent leakt Privates ins Team:** Grants pro Workspace, Review-Policy, Bestätigung bei Übertrag.
- **Mehr Komplexität in Auth:** Provider hinter Trait, genau ein Callback-Pfad, gute Tests statt viele Libs (Abhängigkeitsdisziplin).
- **Mehrverbrauch im Single-User-Betrieb:** Workspace-Prüfung ist ein Integer-Vergleich; Messung gegen Effizienz-Budget in B0.
- **Support-Aufwand durch Hosted (F1):** bewusst später.
