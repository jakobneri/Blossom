# Blossom für Android

Kotlin + Jetpack Compose, ein Modul `app`. Anforderungen: [Spec §15](../docs/spec.md), Entscheidungen: [ADR 0007](../docs/adr/0007-android-app.md), Konventionen: [CLAUDE.md](CLAUDE.md).

```
app/src/main/kotlin/com/n3ri/blossom/
├─ auth/   OAuth (DCR, PKCE, Custom Tab, Refresh), Tokens im Keystore
├─ data/   Ktor-Client für /api/v1, Modelle, Einstellungen, UUIDv7
├─ outbox/ Warteschlange für neue Notizen (Room + WorkManager)
└─ ui/     Compose-Screens, Navigation (eigener Stapel), Markdown, WebView für Graph/Statistik
CaptureActivity.kt  Schnellnotiz (Teilen-Menü, App-Shortcut) → Outbox
```

## Bauen

Braucht JDK 17+ und das Android SDK (Platform 36, Build-Tools 36). `local.properties` mit `sdk.dir=…` oder `ANDROID_HOME`.

```bash
cd android
./gradlew testDebugUnitTest      # Unit-Tests
./gradlew assembleDebug          # app/build/outputs/apk/debug/
./gradlew assembleMessung        # app/build/outputs/apk/messung/, misst die Felder auf einem Gerät
# Release (R8), signiert mit eigenem Schlüssel außerhalb des Repos:
BLOSSOM_KEYSTORE=/pfad/blossom.keystore BLOSSOM_KEYSTORE_PASSWORD=… ./gradlew assembleRelease
```

Debug- und Mess-APK haben eigene App-IDs (`com.n3ri.blossom.neu`, `com.n3ri.blossom.messung`) und laufen neben der normalen App. Die Mess-App braucht kein Netz und zeigt Bildrate, Zeichenzeit und verspätete Bilder für 5, 8 und 12 Felder. APKs gehören nicht ins Repo.

Ohne Schlüssel signiert Release mit dem Debug-Schlüssel des Rechners. Updates lassen sich nur mit demselben Schlüssel über eine installierte App spielen.

Der Server ist beim ersten Start mit `https://blossom.n3ri.com` vorbelegt (`-Pblossom.defaultServer=…` ändert das) und auf dem Login-Screen änderbar.
