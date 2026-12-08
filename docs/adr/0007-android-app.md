# 0007: Android-App (M5): Anmeldung, Statistik-Scope, schlanker Aufbau

- Status: angenommen
- Datum: 2026-12-08

## Kontext

Die Android-App (Spec §15) meldet sich per OAuth an wie ein Agent. Damit fehlten zwei Dinge: `/stats` brauchte `admin`, das es per OAuth nicht gibt (Spec §11), und alle OAuth-Clients wurden als `agent` geführt, sodass Notizen vom Handy `source = agent` trugen. Außerdem soll die App klein und sparsam bleiben (Leitplanke Effizienz).

## Entscheidung

- **Neuer Scope `stats:read`:** erlaubt nur `GET /stats`. Per OAuth anforderbar, aber nicht im Standard-Set: Wer ohne `scope` anfragt, bekommt weiter nur die vier Agent-Scopes. `admin` schließt `stats:read` ein.
- **Client-Art per `software_id`:** Registriert sich ein Client per DCR mit `software_id = "blossom-android"` (RFC 7591), wird sein Client-Eintrag `kind = android` und seine Inhalte `source = android`. Das ist eine Kennzeichnung, keine Sicherheitsgrenze; Rechte hängen weiter nur an den Scopes.
- **Anmeldung in der App:** Discovery über `/.well-known/oauth-authorization-server`, DCR einmal je Server, Authorization Code + PKCE im Custom Tab (Google-Login läuft dort), Redirect `com.n3ri.blossom:/oauth/callback` (privates Schema, RFC 8252). Angefordert werden nur Scopes aus `scopes_supported`, damit die App auch mit älteren Servern läuft. Tokens liegen AES-GCM-verschlüsselt mit einem Schlüssel aus dem Android Keystore; Refresh mit Rotation kurz vor Ablauf und einmal bei 401.
- **Schlanker Aufbau:** ein Modul `app`, keine Navigations-, DI- oder Markdown-Bibliothek (eigener Stapel, kleines Markdown-Subset mit Wikilinks), Ktor mit Android-Engine ohne OkHttp, kotlinx.serialization ohne Ktor-Plugin. Room und WorkManager nur für die Outbox.
- **Graph und Statistik als WebView** auf die Seiten der Webapp statt nativ nachzubauen. Die Webapp bekommt dafür einen Einbettungsmodus, in dem sie das Bearer-Token über eine JS-Schnittstelle der App holt statt das Session-Cookie zu nutzen; die WebView lädt nur Seiten des eigenen Servers.
- **Nachtrag (2026-12-08):** In der WebView blieb die eingebettete Seite am Gerät leer, ohne Fehlermeldung. Zweiter Versuch (0.5.5): öffentliche Bridge-Klasse, WebView im `AndroidView`-Factory mit `MATCH_PARENT`; meldet die Seite nach 12 s nichts Sichtbares, bietet die App den Custom Tab an (Anmeldung des Browsers).
- **Builds lokal:** Release-APK (R8) mit einem Entwickler-Schlüssel außerhalb des Repos (Pfad und Passwort per Gradle-Property oder Umgebung); ohne ihn signiert Gradle mit dem Debug-Schlüssel. Kein CI-Job.

## Konsequenzen

- Die APK bleibt um 2 MB, startet ohne Initialisierung von Bibliotheken.
- `stats:read` erscheint im Consent-Screen als „Statistik ansehen“. Agenten können ihn anfordern, wenn sie wollen; die Daten sind die des eigenen Kontos.
- Graph und Statistik sehen in App und Web gleich aus und werden nur einmal gepflegt; dafür brauchen sie Netz und die WebView.
- Spec §10, §11 und §15 angepasst.
