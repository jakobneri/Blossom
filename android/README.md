# Blossom für Android

Gerüst folgt in Meilenstein M5. Anforderungen: [docs/spec.md §15](../docs/spec.md), Konventionen: [CLAUDE.md](CLAUDE.md).

Geplante Struktur:

```
android/
├─ app/                 Compose-UI, Navigation, Share-Intent
├─ core/data/           Ktor-Client, Repositories, Outbox (Room + WorkManager)
├─ core/auth/           OAuth + PKCE, Keystore
├─ settings.gradle.kts
└─ gradle/libs.versions.toml
```
