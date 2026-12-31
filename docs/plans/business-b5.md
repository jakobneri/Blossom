# Business B5: Passkeys und Verbindung zu einer fremden Instanz

Stand 2026-12-24. B0 bis B4 sind umgesetzt (siehe ADR 0021, Abschnitte „Umsetzung“). Dieser Plan beschreibt den Rest, bevor Code entsteht, weil beide Teile Entscheidungen brauchen, die den Build oder die Sicherheit berühren.

## 1. Passkeys (WebAuthn)

**Umgesetzt (Weg A, 2026-12-24):** `crates/blossom-service/src/webauthn.rs` (Prüfung, eigener kleiner CBOR-Leser, ES256 mit `p256`), `passkey.rs` (Ablauf), Migration 23, REST unter `/session/passkey/...` (siehe `docs/neu/vertrag.md`). Offen: Oberfläche (Registrieren in den Einstellungen, Anmeldeseite) und ein Test mit einem echten Gerät. Der Rest dieses Abschnitts ist die ursprüngliche Planung.

Ziel: Anmelden mit Passkey zusätzlich zu E-Mail und Passwort (Spec F8, Phase B1).

Offene Entscheidung: Bibliothek. `webauthn-rs` ist die verbreitete Wahl, zieht aber `openssl` nach. Das erschwert die Cross-Builds für aarch64 und das Docker-Image (CLAUDE.md: neue Abhängigkeiten nur mit Grund, schlank halten). Zwei Wege:

- **A, empfohlen:** eine Bibliothek mit reiner Rust-Kryptographie wählen (RustCrypto: `p256`, `ed25519-dalek`, `ciborium` für CBOR) und nur das Nötige selbst bauen: Registrierung und Anmeldung mit `none`-Attestierung, Algorithmen ES256 und EdDSA, Prüfung von Challenge, Origin, RP-ID-Hash, Flags und Signaturzähler. Kein Attestierungs-Vertrauensspeicher nötig, weil wir Passkeys nur als Login-Faktor nutzen. Aufwand: etwa 500 Zeilen plus Tests mit Testvektoren aus der WebAuthn-Spec.
- **B:** `webauthn-rs` mit `openssl` (vendored). Weniger eigener Code, dafür größerer Build und Binary.

Schnitt:

1. Migration: Tabelle `credential` kennt schon `kind`; für Passkeys eine eigene Tabelle `passkey` (credential_id, user_id, public_key, sign_count, name, created_at, last_used).
2. Service: `passkey_register_begin/finish` (nur eingeloggt), `passkey_login_begin/finish`, Challenges kurzlebig im Speicher (Ablauf 5 min), Liste und Löschen unter Einstellungen.
3. REST unter `/api/v1/session/passkey/...` (Auth-Rate-Limit), Login-Methode `passkey` in `login_methods`.
4. Web: Anmeldeseite und Einstellungen (Prompt für den UI-Thread).

Sicherheitsregeln: nur über HTTPS-Origin der `public_url`, RP-ID = Host, Zähler nie rückwärts, Verknüpfung nur aus eingeloggter Sitzung.

## 2. Verbindung mit einer fremden Instanz (Modell B)

> Stand 2026-12-24: Bausteine 1, 2 und 4 sind als Server-Teil umgesetzt, mit Token statt OAuth ([ADR 0030](../adr/0030-verbindung-zu-fremder-instanz.md)). Offen: 3 (Konto-Typ `linked`), 5 (Agenten), Oberfläche.

Ziel: Die eigene private Instanz zeigt einen Team-Workspace einer anderen Instanz zusätzlich an. Daten bleiben bei der Firma, nichts wird repliziert (Spec §3).

Bausteine:

1. **Verknüpfung:** Tabelle `remote_instance` (id, name, base_url, oauth_client_id, Token verschlüsselt per Secrets-Datei, scope). Die private Instanz registriert sich per OAuth (bestehender Authorization Server mit DCR/PKCE) als Client bei der fremden Instanz; ein Nutzer mit Konto dort gibt frei. Mehrere Verknüpfungen, je eine einzeln widerrufbar.
2. **Durchreichen:** Anfragen mit `X-Workspace: remote:<id>/<slug>` leitet die eigene Instanz als Proxy an die fremde weiter (nur Inhalts-Endpunkte), mit dem gespeicherten Token. Kein Cache, keine Kopie. Fehler der fremden Seite kommen unverändert durch.
3. **Konten ohne persönlichen Workspace:** Auf der Team-Instanz legt `insert_user` bisher immer einen persönlichen Workspace an. Für verknüpfte Konten braucht es einen Konto-Typ `linked` ohne ihn (Spec §2, Kontoarten).
4. **Sicherheit:** SSRF-Schutz beim Eintragen der `base_url` (nur https, keine privaten Adressen), Token nie in der Datenbank im Klartext, Widerruf auf beiden Seiten, Audit auf der Team-Instanz.
5. **Agenten:** Freigabe je Verbindung gilt wie bei lokalen Teams; der `workspace`-Parameter akzeptiert die Remote-Form.

Reihenfolge: 3, 1, 2, 4, 5, danach Oberfläche. Zusätzlich `require_sso` und JIT-Anlage (Spec §9) und Export beim Verlassen eines Teams.

## Entscheidungen für den Projektinhaber

- Passkeys: Weg A (reine Rust-Kryptographie, mehr eigener Code) oder Weg B (`webauthn-rs`, größerer Build). Empfehlung A.
- Modell B nur bauen, wenn es wirklich Teams mit eigener fremder Instanz gibt. Für „ich hoste für mich und Freunde“ reicht Modell A, das jetzt fertig ist.
