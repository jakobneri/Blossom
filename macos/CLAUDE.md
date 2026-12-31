# macos/: Hinweise für Claude

macOS-App für Blossom (Spec §15a, ADR 0016). Bauen und Testen: siehe README.md (`scripts/build-app.sh`, `scripts/test.sh`).

- SwiftUI, macOS 14+, Swift 6 (strikte Concurrency). Keine Fremd-Abhängigkeiten, nur Apple-Frameworks.
- Getrennt von der iOS-App: Code wird kopiert und angepasst, nicht geteilt. Aussehen und Texte sollen der iOS-App folgen.
- Nur die REST-API `/api/v1` nutzen. Graph, Statistik, Darstellung und Code-Graphen laden per `WKWebView` Seiten der Weboberfläche, die es seit ADR 0028 nicht mehr gibt; die App ist noch nicht auf die neue Oberfläche umgestellt.
- Navigation über `AppNavigation` (ein Stapel je Seitenleisten-Bereich). Neue Listen-Screens laden bei `nav.reloadTick` neu (⌘R).
- Listen im iOS-Look über `CardList`/`CardSection`/`CardLink` (`UI/CommonUI.swift`), macOS kennt kein `.insetGrouped`.
- Texte nur über `L10n` mit Schlüsseln in `Resources/{en,de}.lproj/Localizable.strings`; beide Dateien haben dieselben Schlüssel. Mehrzahl-Formen in `Localizable.stringsdict`.
- Ohne Xcode: Skripte setzen `SDKROOT` auf das macOS-26-SDK der CLT und den Plugin-Pfad für Swift Testing; `swift build` direkt mit SDK 27 scheitert an `@State`.
- Tests dürfen den echten Schlüsselbund-Eintrag der App nicht anfassen (`makeTestAuth()` nutzt eigenen Dienst und eigene UserDefaults).
