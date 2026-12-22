# Besitz je Verzeichnis

Gilt für den Bau der neuen Oberfläche ([ADR 0026](../adr/0026-felder-und-themen.md)), sobald Phase 0 fertig ist. Jeder schreibt nur in seinen Verzeichnissen.

| Rolle | Verzeichnisse | Pakete |
|---|---|---|
| **Kern** | `crates/**`, `docs/**`, `web/src/neu/{felder,punkt,suche,eintrag,bearbeiten,kern,stil,schriften}/**`, `web/src/neu/texte/kern.ts`, gemeinsame Web-Dateien (`App.tsx`, `router.ts`, `api.ts`, `index.css`, `i18n.tsx`, `package.json`) | Phase 0, S1a, S1b, W1, W2, T, R, Umstieg |
| **Einstellungen, Code, Teams** | `web/src/neu/{einstellungen,code,teams}/**`, `web/src/neu/texte/{einstellungen,code,teams}.ts` | W3a, W3b, W4 |
| **Android** | `android/**` | A0, A1, A2 |

Ausnahmen, die alle bearbeiten dürfen:

- `web/src/neu/registry.ts`: eine Zeile je Paket (Route, Name, Lazy-Import). Bei einem Konflikt rebasen.
- [STATUS.md](STATUS.md): nur die Zeile des eigenen Pakets und Pakete, die dadurch startklar werden.

Braucht ein Paket eine Änderung am Vertrag oder an einer gemeinsamen Datei, macht sie der Kern in einem eigenen PR.

Bis zum Umstieg bleiben die alte Oberfläche (`web/src/views`, `web/src/graph`), `macos/`, `ios/`, `deploy/` und `.github/` unverändert.
