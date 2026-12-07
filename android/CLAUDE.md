# android/: Hinweise für Claude

Android-App für Blossom (Spec §15), Meilenstein M5. Das Gradle-Projekt wird in M5 angelegt.

- Kotlin, Jetpack Compose, Ktor-Client. Room nur für die Outbox.
- Online-first: Lesen und Bearbeiten nur online. Neue Notizen offline mit UUIDv7 in die Outbox, WorkManager sendet bei Netz.
- Screens: Ordner, Notiz, Suche, Quick-Capture, Einstellungen. Share-Intent → neue Notiz in `Inbox/`.
- Login: OAuth Authorization Code + PKCE über Custom Tabs (Google als Identität), Tokens im Android Keystore.
- Nur die REST-API `/api/v1` nutzen.
- 3D-Graph v1 nicht nativ; später WebView auf die Graph-Seite.
- App-Icon: `brand/blossom-logo-rose-dark.svg`.
