# Blossom iOS App

Native SwiftUI iOS client for Blossom, rebuilt to match the `ui/terminal-redesign` Mods-und-Bots Terminal UI (sharp `0px` geometry, `1px` structural borders, `16×16` dot-grid backdrop, monospace typography, semantic color roles, and 5 theme presets including light `DRAFTING PAPER`).

- **Tabs**: Notes (folder tree, Markdown viewer, editor with `409` conflict handling, offline outbox), Search (`ALL`, `NOTES`, `KNOWLEDGE`, `CODE`, `#tag`), 3D Graph (`WKWebView` + `window.BlossomApp` synced to the selected theme preset & locale), Knowledge, and More (Theme Swatches, Statistics, Appearance, Code Graphs, Maintenance, Trash, Quick Note, Outbox queue, Sign Out).
- **Command Palette**: Tap the search/command icon in the toolbar (or press `⌘K` with a hardware keyboard) to jump to notes, knowledge, code symbols, views, or theme presets.
- **Authentication**:
  - **Local / Token**: Connect to `http://127.0.0.1:8081` (Simulator) or `http://<mac-ip>:8081` (LAN iPhone) using a token minted by `blossomd token create` (no Google OAuth setup required).
  - **OAuth 2.1 + PKCE**: Dynamic client registration + `ASWebAuthenticationSession` against production Blossom servers.
- **Localization**: Automatic English (`en`) and German (`de`) based on iOS system language.

## Quick Start (Localhost + iOS Simulator)

1. Build `web/dist` and `blossomd`, start the local server, mint a token, and seed sample data:

   ```bash
   ./ios/scripts/dev-local.sh
   ```

   This prints the Server URL (`http://127.0.0.1:8081`) and a Bearer token (also saved in `.blossom-local/token`).

2. Generate the Xcode project and open it:

   ```bash
   cd ios && xcodegen generate && open Blossom.xcodeproj
   ```

3. Run the `Blossom` scheme on an iPhone Simulator, keep **Local / Token** and `http://127.0.0.1:8081`, paste the printed token, and tap **CONNECT**.

## Physical iPhone over Wi-Fi

1. Start `blossomd` bound to all interfaces:

   ```bash
   ./ios/scripts/dev-local.sh --lan
   ```

2. In `ios/Blossom.xcodeproj`, select your Apple Development team under Signing & Capabilities, run on your iPhone, and connect to the printed `http://<your-mac-ip>:8081` URL with the same token.

## Running Unit Tests

```bash
xcodebuild test \
  -project ios/Blossom.xcodeproj \
  -scheme Blossom \
  -destination 'platform=iOS Simulator,name=iPhone 17'
```

## TestFlight / App Store Release

Voraussetzung: Mac mit Xcode 26 und `xcodegen`, bezahltes Apple Developer Program, App-Eintrag in App Store Connect mit Bundle-ID `com.n3ri.blossom.ios`.

```bash
BLOSSOM_TEAM_ID=ABCDE12345 ./ios/scripts/archive.sh   # optional: Build-Nummer als Argument
```

Das Skript archiviert in Release-Konfiguration und lädt direkt zu App Store Connect hoch. `PrivacyInfo.xcprivacy` (keine Datensammlung, UserDefaults CA92.1) und `ITSAppUsesNonExemptEncryption=NO` sind gesetzt. Neue Xcode-Projektdatei nach `project.yml`-Änderungen mit `xcodegen generate` erzeugen und committen. Der OAuth-Redirect `com.n3ri.blossom:/oauth/callback` wird vom Server akzeptiert (RFC 8252, `validate_redirect_uri`).
