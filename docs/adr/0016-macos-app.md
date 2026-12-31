# 0016: macOS-App als eigener nativer Client

- Status: vorgeschlagen
- Datum: 2026-12-10

## Kontext

Blossom hat bisher die Webapp und die Android-App als Oberflächen für den Projektinhaber. Am Mac bleibt nur der Browser. Gewünscht ist ein nativer Mac-Client, der sich wie die Android-App mit einem bestehenden `blossomd` verbindet; am Server ändert sich nichts. einem Mitwirkenden hat auf dem Branch `feat/ios-app` eine SwiftUI-App für iOS gebaut (API-Client, OAuth mit PKCE, Keychain, Outbox, Markdown, WebView-Brücke). Sie dient als Vorlage, soll aber getrennt bleiben: eigener Ordner, eigener PR, keine gemeinsame Xcode-Datei.

## Entscheidung

- **Eigener Ordner `macos/`**, SwiftUI, Mindestversion macOS 14 (für `@Observable`). Code aus der iOS-App wird übernommen und angepasst (AppKit statt UIKit), nicht geteilt. Aussehen und Funktionen folgen der iOS-App: gleiche Farben (`ui.colors` aus `/settings`, ADR 0012), gleiche Screens und Texte (Deutsch und Englisch).
- **Mac-typischer Rahmen:** Die fünf Tabs der iOS-App (Notizen, Suche, Graph, Wissen, Mehr) werden zur Seitenleiste eines Fensters (`NavigationSplitView`), jeder Bereich mit eigenem Navigationsstapel. Dazu Menüleiste mit Kurzbefehlen (⌘N neue Notiz, ⇧⌘N Schnellnotiz, ⌘1–⌘5 Bereiche, ⌘F Suche, ⌘R neu laden, ⌘[ zurück, ⌘E bearbeiten, ⌘S sichern), Hover statt Tippen, Kontextmenüs, Kopieren in die Zwischenablage. „In Safari öffnen“ wird „Im Browser öffnen“ (Standardbrowser).
- **Build ohne Xcode:** Swift Package (`macos/Package.swift`), keine Abhängigkeiten außer Apple-Frameworks. `macos/scripts/build-app.sh` packt das Binary (universal, arm64 und x86_64) mit `Info.plist`, Übersetzungen und Icon zu `Blossom.app` und signiert ad hoc (oder mit `BLOSSOM_SIGN_IDENTITY`). Mit nur den Command Line Tools wird gegen das macOS-26-SDK gebaut, weil das SDK 27 für `@State` ein Makro-Plugin aus Xcode braucht. Das Paket lässt sich trotzdem direkt in Xcode öffnen.
- **Anmeldung wie iOS:** OAuth 2.1 mit DCR und PKCE über `ASWebAuthenticationSession`, Redirect `com.n3ri.blossom:/oauth/callback`, `software_id = com.n3ri.blossom.macos`; alternativ ein API-Token aus `blossomd token create` für lokale Tests. Tokens liegen im Login-Schlüsselbund (Dienst `com.n3ri.blossom.macos`).
- **Graph, Statistik, Darstellung, Code-Graphen** als `WKWebView` auf die Webapp im Einbettungsmodus (`window.BlossomApp`, ADR 0007). Externe Links öffnen im Standardbrowser.
- **Online-first** wie Android (D13): Lesen und Bearbeiten nur online, neue Notizen bei fehlendem Netz mit UUIDv7 in eine lokale Outbox (`~/Library/Application Support/Blossom/outbox.json`), gesendet sobald `NWPathMonitor` wieder Netz meldet.
- **Tests:** Swift Testing (`macos/scripts/test.sh`), darunter ein Live-Test gegen einen lokalen Server, wenn `BLOSSOM_LOCAL_TOKEN` gesetzt ist. Kein CI-Job (Actions-Minuten), wie bei Android.

## Konsequenzen

- der Projektinhaber kann Blossom am Mac nativ nutzen; die App bleibt klein (rund 9 MB universal) und braucht im Leerlauf keine Rechenzeit (keine Polling-Schleifen).
- iOS und macOS haben getrennte Kopien von Core-Code (API, Auth, Modelle). Änderungen an der REST-API müssen in beiden Apps nachgezogen werden. Ein gemeinsames Swift-Paket wäre später möglich, wenn beide Apps gemergt sind.
- Über OAuth angemeldete Mac-Clients werden wie die iOS-App als `kind = agent` geführt, ihre Inhalte als `source = agent`, weil nur `software_id = blossom-android` erkannt wird (ADR 0007). Eine Kennzeichnung als menschlicher Client braucht eine Server-Änderung und ist nicht Teil dieses ADR. Lokale Tokens mit `--kind web` führen zu `source = web`.
- Ohne Developer-ID-Signatur und Notarisierung warnt Gatekeeper beim ersten Start; der Schlüsselbund fragt nach jedem Neubau einmal nach, weil sich die Ad-hoc-Signatur ändert.
- Spec §2 (D13), §5 (Monorepo) und neu §15a angepasst.
