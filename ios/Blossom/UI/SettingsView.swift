import SwiftUI

struct SettingsView: View {
    @Binding var toastMessage: String?
    var onOpenCommandPalette: (() -> Void)? = nil

    @Environment(AppContainer.self) private var container
    @Environment(AuthManager.self) private var auth
    @Environment(OutboxStore.self) private var outbox
    @Environment(BlossomTheme.self) private var theme

    @State private var showQuickCapture = false

    private var versionString: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1.0.0"
    }

    var body: some View {
        VStack(spacing: 0) {
            TerminalTopBar(
                title: L10n.string("settings.title"),
                trailing: {
                    if let onOpenCommandPalette {
                        TerminalIconButton(systemName: "magnifyingglass", action: onOpenCommandPalette)
                    }
                }
            )

            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    ThemeSwatchesView()

                    VStack(alignment: .leading, spacing: 8) {
                        TerminalSectionHeader(title: L10n.string("settings.section.views"))

                        NavigationLink(value: BlossomRoute.codeList) {
                            menuRow(
                                badge: "CODE",
                                role: .code,
                                title: L10n.string("settings.code"),
                                subtitle: L10n.string("settings.code.subtitle")
                            )
                        }
                        .buttonStyle(.plain)

                        NavigationLink(value: BlossomRoute.stats) {
                            menuRow(
                                badge: "STAT",
                                role: .note,
                                title: L10n.string("settings.stats"),
                                subtitle: L10n.string("settings.stats.subtitle")
                            )
                        }
                        .buttonStyle(.plain)

                        NavigationLink(value: BlossomRoute.appearance) {
                            menuRow(
                                badge: "CFG",
                                role: .meta,
                                title: L10n.string("settings.appearance"),
                                subtitle: L10n.string("settings.appearance.subtitle")
                            )
                        }
                        .buttonStyle(.plain)

                        NavigationLink(value: BlossomRoute.maintenance) {
                            menuRow(
                                badge: "MNT",
                                role: .warn,
                                title: L10n.string("settings.maintenance"),
                                subtitle: L10n.string("settings.maintenance.subtitle")
                            )
                        }
                        .buttonStyle(.plain)

                        NavigationLink(value: BlossomRoute.trash) {
                            menuRow(
                                badge: "DEL",
                                role: .danger,
                                title: L10n.string("settings.trash"),
                                subtitle: L10n.string("settings.trash.subtitle")
                            )
                        }
                        .buttonStyle(.plain)

                        Button {
                            showQuickCapture = true
                        } label: {
                            menuRow(
                                badge: "NEW",
                                role: .ok,
                                title: L10n.string("settings.capture"),
                                subtitle: L10n.string("settings.capture.subtitle")
                            )
                        }
                        .buttonStyle(.plain)
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        TerminalSectionHeader(title: L10n.string("settings.section.outbox"))
                        HStack {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(L10n.string("settings.outbox"))
                                    .font(.system(size: 13, weight: .semibold, design: .monospaced))
                                    .foregroundStyle(theme.ink)
                                if outbox.items.isEmpty {
                                    Text(L10n.string("settings.outbox.empty"))
                                        .font(.system(size: 11, design: .monospaced))
                                        .foregroundStyle(theme.inkMuted)
                                } else {
                                    ForEach(outbox.items) { item in
                                        let err = item.lastError.map { " (\($0))" } ?? ""
                                        Text("• \(item.title)\(err)")
                                            .font(.system(size: 11, design: .monospaced))
                                            .foregroundStyle(theme.warn)
                                    }
                                }
                            }
                            Spacer()
                            if !outbox.items.isEmpty {
                                Button(L10n.string("common.send").uppercased()) {
                                    Task { await outbox.flush() }
                                }
                                .buttonStyle(TerminalButtonStyle(variant: .secondary))
                            }
                        }
                        .terminalCard()
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        TerminalSectionHeader(title: L10n.string("settings.section.connection"))
                        VStack(alignment: .leading, spacing: 10) {
                            infoRow(L10n.string("settings.server"), value: auth.serverURL)
                            Rectangle().fill(theme.border).frame(height: 1)
                            infoRow(
                                L10n.string("settings.auth_mode"),
                                value: auth.session?.mode == .apiToken
                                    ? L10n.string("settings.auth_mode.token")
                                    : L10n.string("settings.auth_mode.oauth")
                            )
                            if let scope = auth.session?.scope, !scope.isEmpty {
                                Rectangle().fill(theme.border).frame(height: 1)
                                infoRow(
                                    L10n.string("settings.scopes"),
                                    value: scope.replacingOccurrences(of: " ", with: ", ")
                                )
                            }
                            Rectangle().fill(theme.border).frame(height: 1)
                            infoRow(L10n.string("settings.version"), value: versionString)
                        }
                        .terminalCard()
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        TerminalSectionHeader(title: L10n.string("settings.section.session"))
                        Button(L10n.string("settings.sign_out").uppercased()) {
                            Task { await container.signOut() }
                        }
                        .buttonStyle(TerminalButtonStyle(variant: .danger, fullWidth: true))
                    }
                }
                .padding(14)
            }
            .background(TerminalDotGridBackground())
        }
        .toolbar(.hidden, for: .navigationBar)
        .sheet(isPresented: $showQuickCapture) {
            QuickCaptureSheet(toastMessage: $toastMessage)
        }
        .task {
            await container.userSettings.refresh()
        }
    }

    private func menuRow(badge: String, role: TerminalRole, title: String, subtitle: String) -> some View {
        HStack(spacing: 12) {
            TerminalBadge(text: badge, role: role)
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 13, weight: .semibold, design: .monospaced))
                    .foregroundStyle(theme.ink)
                Text(subtitle)
                    .font(.system(size: 10.5, design: .monospaced))
                    .foregroundStyle(theme.inkMuted)
                    .lineLimit(1)
            }
            Spacer()
            Image(systemName: "chevron.right")
                .font(.system(size: 11, weight: .bold))
                .foregroundStyle(theme.inkMuted)
        }
        .terminalCard()
    }

    private func infoRow(_ title: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title.uppercased())
                .font(.system(size: 10, weight: .bold, design: .monospaced))
                .foregroundStyle(theme.inkMuted)
            Text(value)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(theme.ink)
                .textSelection(.enabled)
        }
    }
}
