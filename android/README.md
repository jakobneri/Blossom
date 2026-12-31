# Blossom für Android

Kotlin + Jetpack Compose, ein Modul `app`. Anforderungen: [Spec §15](../docs/spec.md), Entscheidungen: [ADR 0007](../docs/adr/0007-android-app.md), Konventionen: [CLAUDE.md](CLAUDE.md).

```
app/src/main/kotlin/com/n3ri/blossom/
├─ auth/   OAuth (DCR, PKCE, Custom Tab, Refresh), Tokens im Keystore
├─ data/   Einstellungen, Serverversion, Modelle der Anmeldung, UUIDv7
├─ neu/    die Oberfläche: Bühne mit Feldern, Einträge, Einstellungen, Team, Wege; REST-Client, Warteschlange (WorkManager)
├─ outbox/ übernimmt Notizen der alten App in die Warteschlange (Room, entfällt später)
├─ update/ In-App-Update
└─ ui/     Wurzel (Anmeldung oder neue Oberfläche) und Theme
CaptureActivity.kt  Schnellnotiz (Teilen-Menü, App-Shortcut) → Warteschlange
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

Das Server-Feld auf dem Login-Screen ist beim ersten Start leer (`-Pblossom.defaultServer=…` belegt es vor). Wer mit 0.9.5 oder früher angemeldet war, behält seine Adresse.
