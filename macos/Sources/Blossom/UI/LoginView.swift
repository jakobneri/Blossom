import AppKit
import SwiftUI

struct LoginView: View {
    enum LoginMode: Int, CaseIterable, Identifiable {
        case localToken = 0
        case oauth = 1
        var id: Int { rawValue }
    }

    @Environment(AuthManager.self) private var auth
    @Environment(BlossomTheme.self) private var theme

    @State private var serverURL: String = ""
    @State private var token: String = ""
    @State private var mode: LoginMode = .localToken
    @State private var isBusy = false
    @State private var errorMessage: String?

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                Spacer(minLength: 36)

                BlossomLogoImage()
                    .resizable()
                    .scaledToFit()
                    .frame(width: 128, height: 128)
                    .clipShape(RoundedRectangle(cornerRadius: 28, style: .continuous))
                    .shadow(color: theme.rose.opacity(0.25), radius: 18, y: 6)

                VStack(spacing: 4) {
                    Text(L10n.string("app.name"))
                        .font(.system(size: 38, weight: .light))
                        .tracking(2)
                        .foregroundStyle(theme.roseGradient)
                    Text(L10n.string("app.tagline"))
                        .font(.subheadline)
                        .foregroundStyle(theme.muted)
                }

                Picker("", selection: $mode) {
                    Text(L10n.string("login.mode.token")).tag(LoginMode.localToken)
                    Text(L10n.string("login.mode.oauth")).tag(LoginMode.oauth)
                }
                .pickerStyle(.segmented)
                .padding(.top, 8)

                VStack(alignment: .leading, spacing: 12) {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text(L10n.string("login.server.label"))
                                .font(.caption.weight(.medium))
                                .foregroundStyle(theme.muted)
                            Spacer()
                            Button(L10n.string("login.localhost.preset")) {
                                serverURL = "http://127.0.0.1:8081"
                            }
                            .font(.caption)
                            .buttonStyle(.plain)
                            .foregroundStyle(theme.rose)
                        }

                        TextField(L10n.string("login.server.placeholder"), text: $serverURL)
                            .textFieldStyle(.plain)
                            .autocorrectionDisabled()
                            .padding(12)
                            .background(theme.slate, in: RoundedRectangle(cornerRadius: 10))
                            .overlay(RoundedRectangle(cornerRadius: 10).stroke(theme.line, lineWidth: 1))
                            .foregroundStyle(theme.ink)
                    }

                    if mode == .localToken {
                        VStack(alignment: .leading, spacing: 6) {
                            Text(L10n.string("login.token.label"))
                                .font(.caption.weight(.medium))
                                .foregroundStyle(theme.muted)

                            SecureField(L10n.string("login.token.placeholder"), text: $token)
                                .textFieldStyle(.plain)
                                .padding(12)
                                .onSubmit { if canSubmit && !isBusy { submit() } }
                                .background(theme.slate, in: RoundedRectangle(cornerRadius: 10))
                                .overlay(RoundedRectangle(cornerRadius: 10).stroke(theme.line, lineWidth: 1))
                                .foregroundStyle(theme.ink)

                            Text(L10n.string("login.token.hint"))
                                .font(.caption2)
                                .foregroundStyle(theme.muted)
                        }
                    } else {
                        Text(L10n.string("login.oauth.hint"))
                            .font(.caption)
                            .foregroundStyle(theme.muted)
                    }
                }

                Button {
                    submit()
                } label: {
                    HStack {
                        if isBusy {
                            ProgressView().controlSize(.small).tint(theme.night)
                        } else {
                            Text(mode == .localToken ? L10n.string("login.button.connect") : L10n.string("login.button.oauth"))
                                .fontWeight(.semibold)
                        }
                    }
                    .frame(maxWidth: .infinity)
                    .frame(height: 34)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .keyboardShortcut(.defaultAction)
                .tint(theme.rose)
                .foregroundStyle(theme.night)
                .disabled(isBusy || !canSubmit)

                if let errorMessage {
                    Text(errorMessage)
                        .font(.footnote)
                        .foregroundStyle(theme.danger)
                        .multilineTextAlignment(.center)
                }

                Spacer(minLength: 24)
            }
            .padding(.horizontal, 28)
            .frame(maxWidth: 440)
            .frame(maxWidth: .infinity)
        }
        .background(theme.backgroundGradient.ignoresSafeArea())
        .hiddenWindowToolbarBackground()
        .onAppear {
            if serverURL.isEmpty {
                serverURL = auth.savedServerURL
            }
        }
    }

    private var canSubmit: Bool {
        let hasServer = !serverURL.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        if mode == .localToken {
            return hasServer && !token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        }
        return hasServer
    }

    private func submit() {
        errorMessage = nil
        isBusy = true
        Task {
            defer { isBusy = false }
            do {
                switch mode {
                case .localToken:
                    try await auth.loginWithToken(server: serverURL, token: token)
                case .oauth:
                    try await auth.startOAuthLogin(server: serverURL)
                }
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }
}

/// The Blossom logo from the app bundle (`Resources/blossom-logo.png`); empty when run outside
/// the bundle (e.g. `swift run`).
private struct BlossomLogoImage {
    func resizable() -> Image {
        if let url = Bundle.main.url(forResource: "blossom-logo", withExtension: "png"),
           let image = NSImage(contentsOf: url) {
            return Image(nsImage: image).resizable()
        }
        return Image(systemName: "camera.macro").resizable()
    }
}

private extension View {
    /// No empty title bar strip above the login form (macOS 15+; macOS 14 keeps the default).
    @ViewBuilder
    func hiddenWindowToolbarBackground() -> some View {
        if #available(macOS 15.0, *) {
            toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
        } else {
            self
        }
    }
}
