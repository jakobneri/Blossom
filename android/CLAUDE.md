# android/: Hinweise für Claude

Android-App für Blossom (Spec §15, ADR 0007, 0026, 0029). Bauen und Testen: siehe README.md (`./gradlew testDebugUnitTest assembleDebug`).

- Kotlin, Jetpack Compose, Ktor-Client (Android-Engine), kotlinx.serialization. Room nur, um Notizen der alten App zu übernehmen (`outbox/`). Keine Navigations-, DI- oder Markdown-Bibliothek.
- Es gibt nur die neue Oberfläche (`neu/`). Der Debug-Build („Blossom Test“) läuft mit Beispieldaten ohne Anmeldung, der Release-Build mit dem Server.
- Online-first: Bearbeiten nur online. Neue Einträge und Zuordnungen ohne Netz kommen in die Warteschlange (`neu/Warteschlange.kt`), WorkManager sendet bei Netz. Schnellnotiz aus dem Teilen-Menü landet dort auch.
- Login: OAuth Authorization Code + PKCE über Custom Tabs (Google als Identität), Tokens im Android Keystore.
- Nur die REST-API `/api/v1` nutzen. Keine WebView.
- Versionen: AGP 8.13 + compileSdk 36; neuere Compose-BOMs (ab 2026) verlangen AGP 9 und compileSdk 37.
- App-Icon: `brand/blossom-logo-rose-dark.svg`.
- Server und App versionieren getrennt. `ServerVersion.MIN` (data/ServerVersion.kt) anheben, sobald die App eine API braucht, die ältere Server nicht haben; beim Start warnt die App sonst per Dialog (`/health` liefert die Server-Version).
- In-App-Update (ADR 0024, `update/`): prüft GitHub-Releases `android-v*` (einmal täglich beim Start, sonst auf Knopfdruck), lädt die APK, prüft SHA-256/Paketname/Versionscode und installiert per `PackageInstaller`. Android verlangt einmalig die Freigabe „Installation aus dieser Quelle“ und fragt meist beim Installieren nach. Jede neue App-Version braucht ein Release `android-v<versionName>` mit einer `.apk`, sonst sehen installierte Apps sie nicht.
- Update-Einstellungen (ADR 0025, `update/UpdatePrefs.kt`): Prüfhäufigkeit täglich/wöchentlich/nie (nur beim App-Start) und optional „Updates selbst installieren“; Android fragt trotzdem nach.
