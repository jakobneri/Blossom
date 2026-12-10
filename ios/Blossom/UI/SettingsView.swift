import SwiftUI

struct SettingsView: View {
    @Binding var toastMessage: String?

    @Environment(AppContainer.self) private var container
    @Environment(AuthManager.self) private var auth
    @Environment(OutboxStore.self) private var outbox
    @Environment(BlossomTheme.self) private var theme

    @State private var showQuickCapture = false

    private var versionString: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1.0.0"
    }

    var body: some View {
        List {
            Section {
                NavigationLink(value: BlossomRoute.stats) {
                    menuRow(
                        icon: "chart.bar.fill",
                        title: L10n.string("settings.stats"),
                        subtitle: L10n.string("settings.stats.subtitle")
                    )
                }

                NavigationLink(value: BlossomRoute.appearance) {
                    menuRow(
                        icon: "paintpalette.fill",
                        title: L10n.string("settings.appearance"),
                        subtitle: L10n.string("settings.appearance.subtitle")
                    )
                }

                NavigationLink(value: BlossomRoute.codeList) {
                    menuRow(
                        icon: "chevron.left.forwardslash.chevron.right",
                        title: L10n.string("settings.code"),
                        subtitle: L10n.string("settings.code.subtitle")
                    )
                }

                Button {
                    showQuickCapture = true
                } label: {
                    menuRow(
                        icon: "plus.circle.fill",
                        title: L10n.string("settings.capture"),
                        subtitle: L10n.string("settings.capture.subtitle")
                    )
                }
            }
            .listRowBackground(theme.slate.opacity(0.65))

            Section {
                HStack {
                    VStack(alignment: .leading, spacing: 3) {
                        Text(L10n.string("settings.outbox"))
                            .foregroundStyle(theme.ink)
                        if outbox.items.isEmpty {
                            Text(L10n.string("settings.outbox.empty"))
                                .font(.caption)
                                .foregroundStyle(theme.muted)
                        } else {
                            ForEach(outbox.items) { item in
                                let err = item.lastError.map { " (\($0))" } ?? ""
                                Text("\(item.title)\(err)")
                                    .font(.caption)
                                    .foregroundStyle(theme.muted)
                            }
                        }
                    }
                    Spacer()
                    if !outbox.items.isEmpty {
                        Button(L10n.string("common.send")) {
                            Task { await outbox.flush() }
                        }
                        .buttonStyle(.bordered)
                        .tint(theme.rose)
                    }
                }
            }
            .listRowBackground(theme.slate.opacity(0.65))

            Section {
                infoRow(L10n.string("settings.server"), value: auth.serverURL)
                infoRow(
                    L10n.string("settings.auth_mode"),
                    value: auth.session?.mode == .apiToken
                        ? L10n.string("settings.auth_mode.token")
                        : L10n.string("settings.auth_mode.oauth")
                )
                if let scope = auth.session?.scope, !scope.isEmpty {
                    infoRow(
                        L10n.string("settings.scopes"),
                        value: scope.replacingOccurrences(of: " ", with: ", ")
                    )
                }
                infoRow(L10n.string("settings.version"), value: versionString)
            }
            .listRowBackground(theme.slate.opacity(0.65))

            Section {
                Button(role: .destructive) {
                    Task { await container.signOut() }
                } label: {
                    Text(L10n.string("settings.sign_out"))
                        .frame(maxWidth: .infinity, alignment: .center)
                }
            }
            .listRowBackground(theme.slate.opacity(0.65))
        }
        .listStyle(.insetGrouped)
        .blossomListSurface(theme)
        .navigationTitle(L10n.string("settings.title"))
        .navigationBarTitleDisplayMode(.inline)
        .sheet(isPresented: $showQuickCapture) {
            QuickCaptureSheet(toastMessage: $toastMessage)
        }
        .task {
            await container.userSettings.refresh()
        }
    }

    private func menuRow(icon: String, title: String, subtitle: String) -> some View {
        HStack(spacing: 12) {
            Image(systemName: icon)
                .foregroundStyle(theme.rose)
                .frame(width: 24)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .foregroundStyle(theme.ink)
                Text(subtitle)
                    .font(.caption)
                    .foregroundStyle(theme.muted)
            }
        }
        .padding(.vertical, 2)
    }

    private func infoRow(_ title: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
                .foregroundStyle(theme.ink)
            Text(value)
                .font(.caption)
                .foregroundStyle(theme.muted)
                .textSelection(.enabled)
        }
        .padding(.vertical, 2)
    }
}
