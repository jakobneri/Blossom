# Blossom für macOS

Nativer Mac-Client für Blossom in SwiftUI. Er verbindet sich mit einem bestehenden `blossomd` über die REST-API `/api/v1`, wie die Android-App. Aussehen und Funktionen folgen der iOS-App von einem Mitwirkenden, die als Vorlage diente. Anforderungen: [Spec §15a](../docs/spec.md), Entscheidungen: [ADR 0016](../docs/adr/0016-macos-app.md), Konventionen: [CLAUDE.md](CLAUDE.md).

```
Sources/Blossom/
├─ App/    App, Fenster, Menüleiste (Kurzbefehle)
├─ Core/   REST-Client, OAuth (DCR, PKCE, Refresh), Schlüsselbund, Modelle, Outbox, UUIDv7
├─ Theme/  Farben, ui.colors aus /settings
└─ UI/     Seitenleiste, Ordner, Notiz, Editor, Suche, Wissen, Mehr, Markdown, WebView-Brücke
Resources/ Übersetzungen (de, en), Logo
Support/   Info.plist, Icon-Vorlage
scripts/   build-app.sh, test.sh, dev-local.sh, make-icon.swift
```

## Funktionen

- **Seitenleiste** mit den fünf Bereichen der iOS-App: Notizen, Suche, Graph, Wissen, Mehr.
- **Notizen:** Ordnerbaum, Markdown-Ansicht mit Wikilinks und Tags, Editor mit Konflikterkennung (409), Löschen, Teilen, Markdown kopieren.
- **Suche:** Alle, Notizen, Wissen, Code und `#tag`.
- **Wissen:** Fakten der Agenten aufklappen, kopieren, vergessen.
- **Graph, Statistik, Darstellung, Code-Graphen:** eingebettete Webapp (`WKWebView`).
- **Schnellnotiz und Outbox:** neue Notizen werden auch ohne Netz gespeichert und später gesendet.
- **Anmeldung:** OAuth 2.1 + PKCE (Google) oder lokales API-Token.

| Kurzbefehl | Aktion |
|---|---|
| ⌘N / ⇧⌘N | Neue Notiz / Schnellnotiz |
| ⌘1 … ⌘5 | Notizen, Suche, Graph, Wissen, Mehr |
| ⌘F | Suche |
| ⌘R | Neu laden |
| ⌘[ | Zurück |
| ⌘E / ⌘S | Notiz bearbeiten / sichern |

## Bauen

Braucht macOS 14+ und die Xcode Command Line Tools (`xcode-select --install`). Xcode selbst ist nicht nötig, `Package.swift` lässt sich aber in Xcode öffnen.

```bash
./macos/scripts/build-app.sh            # Release → macos/build/Blossom.app (universal)
./macos/scripts/build-app.sh --debug    # Debug, Server mit http://127.0.0.1:8081 vorbelegt
./macos/scripts/build-app.sh --open     # bauen und starten
./macos/scripts/test.sh                 # Unit-Tests (Swift Testing)
```

Signiert wird ad hoc. Für die Weitergabe `BLOSSOM_SIGN_IDENTITY="Developer ID Application: …"` setzen und die App notarisieren lassen, sonst warnt Gatekeeper beim ersten Start (Rechtsklick → Öffnen).

## Lokal testen

```bash
./macos/scripts/dev-local.sh --bg       # blossomd auf 127.0.0.1:8081, Token, Beispieldaten
./macos/scripts/build-app.sh --debug --open
```

In der App **Lokal / Token** wählen, `http://127.0.0.1:8081` lassen und das Token aus `.blossom-local/token` einfügen. Der Live-Test läuft mit:

```bash
BLOSSOM_LOCAL_TOKEN="$(cat .blossom-local/token)" ./macos/scripts/test.sh
```

Stoppen: `kill "$(cat .blossom-local/blossomd.pid)"`.

Nach jedem Neubau fragt der Schlüsselbund einmal, ob Blossom den gespeicherten Zugang lesen darf, weil sich die Ad-hoc-Signatur ändert. „Immer erlauben“ beendet das bis zum nächsten Build.
