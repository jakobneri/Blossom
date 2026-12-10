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
    let cache: BlossomCache

    init() {
        let auth = AuthManager()
        let api = BlossomAPI(auth: auth)
        let outbox = OutboxStore(api: api)
        let theme = BlossomTheme()
        let userSettings = UserSettingsSync(api: api, theme: theme)
        let cache = BlossomCache()

        self.auth = auth
        self.api = api
        self.outbox = outbox
        self.theme = theme
        self.userSettings = userSettings
        self.cache = cache

        outbox.startMonitoring()
    }

    func onSessionReady() async {
        cache.warmSession(api: api)
        await userSettings.refresh()
        await outbox.flush()
    }

    func signOut() async {
        cache.clear()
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
                .preferredColorScheme(container.theme.isLight ? .light : .dark)
                .tint(container.theme.focus)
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
