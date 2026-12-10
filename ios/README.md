# Blossom iOS App

Native SwiftUI iOS client for Blossom, matching the `android/` feature set (Spec §15, ADR 0007, ADR 0012):

- **Tabs**: Notes (folder tree, Markdown viewer, editor with `409` conflict handling, offline outbox), Search (`All`, `Notes`, `Knowledge`, `Code`, `#tag`), 3D Graph (`WKWebView` + `window.BlossomApp`), Agent Knowledge, and More (Statistics, Appearance, Code Graphs, Quick Note, Outbox queue, Sign Out).
- **Authentication**:
  - **Local / API Token**: Connect to `http://127.0.0.1:8081` (Simulator) or `http://<mac-ip>:8081` (LAN iPhone) using a token minted by `blossomd token create` (no Google OAuth setup required).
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

3. Run the `Blossom` scheme on an iPhone Simulator, select **Local / Token**, keep `http://127.0.0.1:8081`, paste the printed token, and tap **Connect**.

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
  -destination 'platform=iOS Simulator,name=iPhone 16'
```
