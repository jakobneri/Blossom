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

        outbox.startMonitoring()
    }

    func onSessionReady() async {
        await userSettings.refresh()
        await outbox.flush()
    }

    func signOut() async {
        await auth.logout(revoke: true)
        userSettings.clear()
    }
}

@main
struct BlossomApp: App {
    @State private var container = AppContainer()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(container)
                .environment(container.auth)
                .environment(container.theme)
                .environment(container.outbox)
                .preferredColorScheme(.dark)
                .tint(container.theme.rose)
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
    }
}
