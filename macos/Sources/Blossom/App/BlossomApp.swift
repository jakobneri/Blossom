import AppKit
import Observation
import SwiftUI

@Observable
@MainActor
final class AppContainer {
    let auth: AuthManager
    let api: BlossomAPI
    let outbox: OutboxStore
    let theme: BlossomTheme
    let userSettings: UserSettingsSync
    let nav: AppNavigation

    init() {
        let auth = AuthManager()
        let api = BlossomAPI(auth: auth)
        let outbox = OutboxStore(api: api)
        let theme = BlossomTheme()
        let userSettings = UserSettingsSync(api: api, theme: theme)

        self.auth = auth
        self.api = api
        self.outbox = outbox
        self.theme = theme
        self.userSettings = userSettings
        self.nav = AppNavigation()

        outbox.startMonitoring()
    }

    func onSessionReady() async {
        await userSettings.refresh()
        await outbox.flush()
    }

    func signOut() async {
        await auth.logout(revoke: true)
        userSettings.clear()
        nav.reset()
    }
}

/// Quits the app when its only window closes, like most single-window Mac apps.
final class BlossomAppDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }
}

@main
struct BlossomApp: App {
    @NSApplicationDelegateAdaptor(BlossomAppDelegate.self) private var appDelegate
    @State private var container = AppContainer()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        Window(L10n.string("app.name"), id: "main") {
            RootView()
                .environment(container)
                .environment(container.auth)
                .environment(container.theme)
                .environment(container.outbox)
                .environment(container.nav)
                .preferredColorScheme(.dark)
                .tint(container.theme.rose)
                .frame(minWidth: 820, minHeight: 540)
                .onChange(of: scenePhase) { _, phase in
                    guard phase == .active, container.auth.session != nil else { return }
                    Task {
                        await container.onSessionReady()
                    }
                }
                .task(id: container.auth.session?.accessToken) {
                    guard container.auth.session != nil else { return }
                    await container.onSessionReady()
                }
        }
        .defaultSize(width: 1100, height: 720)
        .windowToolbarStyle(.unified)
        .commands {
            BlossomCommands(container: container)
        }
    }
}

/// Menu bar commands. Mirrors the iOS tab bar and toolbar buttons as Mac menu items with shortcuts.
struct BlossomCommands: Commands {
    let container: AppContainer

    private var signedIn: Bool { container.auth.session != nil }

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button(L10n.string("note.new")) {
                container.nav.requestNewNote()
            }
            .keyboardShortcut("n")
            .disabled(!signedIn)

            Button(L10n.string("capture.title")) {
                container.nav.showQuickCapture = true
            }
            .keyboardShortcut("n", modifiers: [.command, .shift])
            .disabled(!signedIn)
        }

        CommandMenu(L10n.string("menu.go")) {
            // Inactive while signed out.
            Group {
                ForEach(Array(SidebarSection.allCases.enumerated()), id: \.element) { index, section in
                    Button(section.title) {
                        container.nav.select(section)
                    }
                    .keyboardShortcut(KeyEquivalent(Character(String(index + 1))))
                }

                Divider()

                Button(L10n.string("menu.find")) {
                    container.nav.select(.search)
                }
                .keyboardShortcut("f")

                Button(L10n.string("menu.back")) {
                    container.nav.goBack()
                }
                .keyboardShortcut("[")

                Button(L10n.string("common.reload")) {
                    container.nav.reload()
                }
                .keyboardShortcut("r")
            }
            .disabled(!signedIn)
        }

        CommandGroup(after: .appSettings) {
            Button(L10n.string("settings.sign_out")) {
                Task { await container.signOut() }
            }
            .disabled(!signedIn)
        }
    }
}
