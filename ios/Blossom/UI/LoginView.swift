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
            VStack(spacing: 18) {
                Spacer(minLength: 24)

                VStack(spacing: 14) {
                    Group {
                        if theme.isLight {
                            Image("BlossomLogo")
                                .renderingMode(.template)
                                .resizable()
                                .scaledToFit()
                                .foregroundStyle(theme.focus)
                        } else {
                            Image("BlossomLogo")
                                .resizable()
                                .scaledToFit()
                        }
                    }
                    .frame(width: 100, height: 100)

                    VStack(spacing: 4) {
                        Text("BLOSSOM")
                            .font(.system(size: 26, weight: .bold, design: .monospaced))
                            .tracking(4)
                            .foregroundStyle(theme.ink)
                        Text(L10n.string("app.tagline"))
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(theme.inkMuted)
                    }

                    HStack(spacing: 0) {
                        modeTab(title: L10n.string("login.mode.token"), target: .localToken)
                        modeTab(title: L10n.string("login.mode.oauth"), target: .oauth)
                    }
                    .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))

                    VStack(alignment: .leading, spacing: 12) {
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                Text(L10n.string("login.server.label").uppercased())
                                    .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                                    .foregroundStyle(theme.inkMuted)
                                Spacer()
                                Button(L10n.string("login.localhost.preset")) {
                                    serverURL = "http://127.0.0.1:8081"
                                }
                                .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                                .foregroundStyle(theme.focus)
                                .buttonStyle(.plain)
                            }

                            TextField(L10n.string("login.server.placeholder"), text: $serverURL)
                                .font(.system(size: 12.5, design: .monospaced))
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                                .keyboardType(.URL)
                                .padding(10)
                                .background(theme.bg)
                                .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))
                                .foregroundStyle(theme.ink)
                        }

                        if mode == .localToken {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(L10n.string("login.token.label").uppercased())
                                    .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                                    .foregroundStyle(theme.inkMuted)

                                SecureField(L10n.string("login.token.placeholder"), text: $token)
                                    .font(.system(size: 12.5, design: .monospaced))
                                    .textInputAutocapitalization(.never)
                                    .autocorrectionDisabled()
                                    .padding(10)
                                    .background(theme.bg)
                                    .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))
                                    .foregroundStyle(theme.ink)

                                Text(L10n.string("login.token.hint"))
                                    .font(.system(size: 10.5, design: .monospaced))
                                    .foregroundStyle(theme.inkMuted)
                            }
                        } else {
                            Text(L10n.string("login.oauth.hint"))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(theme.inkDim)
                        }
                    }

                    Button {
                        submit()
                    } label: {
                        if isBusy {
                            ProgressView()
                                .tint(theme.ctaFg)
                        } else {
                            Text(mode == .localToken ? L10n.string("login.button.connect") : L10n.string("login.button.oauth"))
                        }
                    }
                    .buttonStyle(TerminalButtonStyle(variant: .primary, fullWidth: true))
                    .disabled(isBusy || !canSubmit)

                    if let errorMessage {
                        Text(errorMessage)
                            .font(.system(size: 11.5, design: .monospaced))
                            .foregroundStyle(theme.danger)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(8)
                            .background(theme.dangerBg)
                            .overlay(Rectangle().stroke(theme.danger, lineWidth: 1))
                    }
                }
                .padding(20)
                .background(theme.raised)
                .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))

                Button {
                    theme.cyclePreset()
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "paintpalette")
                        Text(theme.palette.name)
                        HStack(spacing: 3) {
                            ForEach(Array(theme.palette.swatchColors.enumerated()), id: \.offset) { _, color in
                                Rectangle()
                                    .fill(color)
                                    .frame(width: 8, height: 8)
                                    .overlay(Rectangle().stroke(theme.border, lineWidth: 0.5))
                            }
                        }
                    }
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .foregroundStyle(theme.inkDim)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(theme.surface)
                    .overlay(Rectangle().stroke(theme.border, lineWidth: 1))
                }
                .buttonStyle(.plain)

                Spacer(minLength: 20)
            }
            .padding(.horizontal, 20)
        }
        .background(TerminalDotGridBackground())
        .onAppear {
            if serverURL.isEmpty {
                serverURL = auth.savedServerURL
            }
        }
    }

    private func modeTab(title: String, target: LoginMode) -> some View {
        let selected = mode == target
        return Button {
            mode = target
        } label: {
            Text(title)
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                .foregroundStyle(selected ? theme.focus : theme.inkDim)
                .frame(maxWidth: .infinity)
                .frame(height: 34)
                .background(selected ? theme.focusBg : theme.surface)
        }
        .buttonStyle(.plain)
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
