# 0024: Selbst-Updates für Server und Android-App

- Status: angenommen
- Datum: 2026-12-14

## Kontext

Wer Blossom selbst hostet (Docker), musste bisher Updates per Kommandozeile einspielen; die Android-App kam als APK von Hand. Setup läuft schon im Browser (ADR 0020), Updates sollen es auch.

## Entscheidung

**Quelle der Wahrheit sind GitHub-Releases.** `release-image.yml` legt nach jedem Image-Build das Release `server-v<Version>` an (Tag bewusst nicht `v*`, damit `release.yml` keine Cross-Builds startet). Die App-Releases heißen weiter `android-v<Version>` (`release-apk.yml`).

**Server:** `blossomd` fragt `GET /repos/<repo>/releases` bei GitHub ab, nur wenn jemand Einstellungen → Update öffnet, mit sechs Stunden Cache und ohne Hintergrund-Job. `[update] check = false` schaltet das ab. Ein Container kann sich nicht selbst ersetzen. Deshalb gibt es ein optionales Compose-Profil `updater` (Watchtower-Fork mit HTTP-API, nur für den Blossom-Container freigegeben, ohne Abfrageintervall). Der Button „Jetzt aktualisieren“ ruft dessen API mit einem Token aus der Umgebung auf; `setup.sh` richtet das auf Wunsch ein. Ohne Updater zeigt die Seite den Befehl. Der Docker-Socket ist Root-Äquivalent auf dem Host, deshalb ist der Updater opt-in und nicht Standard.

**Android:** Die App prüft die Releases `android-v*` (einmal täglich beim Start und auf Knopfdruck), lädt die APK in den App-Cache, prüft SHA-256 (GitHub-`digest`), Paketname und Versionscode und übergibt sie dem `PackageInstaller`. Android erlaubt ein Update nur mit demselben Signaturschlüssel. Grenzen von Android: Beim ersten Mal muss der Nutzer „Installation aus dieser Quelle“ freigeben, und beim Installieren fragt Android in der Regel nach. Ab Android 12 kann das System bei Updates der selbst installierten App auf die Rückfrage verzichten, garantiert ist das nicht.

Nicht Teil dieser Entscheidung: Server-Updates für systemd-Installationen im Browser (dort bleibt `deploy/update.sh`; des Projektinhabers Pi hat Auto-Deploy per Runner) und APK-Builds in CI (Release-APKs entstehen weiter lokal und werden per `release-apk.yml` veröffentlicht).

## Folgen

- Neue Server-Version = `Cargo.toml` anheben und mergen; Image, Release und damit die Update-Anzeige entstehen automatisch.
- Neue App-Version = APK bauen, `release-apk.yml` starten; installierte Apps ab 0.8.0 bieten sie an.
- Die Update-Abfrage ist der einzige ausgehende Aufruf von `blossomd` an GitHub (abschaltbar).
