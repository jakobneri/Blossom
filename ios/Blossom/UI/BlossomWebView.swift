import SafariServices
import SwiftUI
import WebKit

struct BlossomWebViewScreen: View {
    let title: String
    let page: String
    var showBack: Bool = false
    let onOpenNote: (String) -> Void
    let onOpenEntity: (String) -> Void
    var onOpenCommandPalette: (() -> Void)? = nil

    @Environment(AppContainer.self) private var container
    @Environment(AuthManager.self) private var auth
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var token: String?
    @State private var isLoading = true
    @State private var problems: [String] = []
    @State private var reloadCounter = 0
    @State private var knowledgeSheet: Knowledge?
    @State private var showSafari = false

    private var fullURL: URL? {
        let base = auth.serverURL.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        let cleanedPage = page.hasPrefix("/") ? String(page.dropFirst()) : page
        return URL(string: "\(base)/\(cleanedPage)")
    }

    private var webLocale: String {
        let preferred = Locale.preferredLanguages.first?.lowercased() ?? "en"
        return preferred.hasPrefix("de") ? "de" : "en"
    }

    var body: some View {
        VStack(spacing: 0) {
            TerminalTopBar(
                title: title,
                showBack: showBack,
                onBack: { dismiss() },
                trailing: {
                    HStack(spacing: 6) {
                        if let onOpenCommandPalette {
                            TerminalIconButton(systemName: "magnifyingglass", action: onOpenCommandPalette)
                        }
                        TerminalIconButton(systemName: "arrow.clockwise") {
                            problems.removeAll()
                            reloadCounter += 1
                        }
                        if fullURL != nil {
                            TerminalIconButton(systemName: "safari") {
                                showSafari = true
                            }
                        }
                    }
                }
            )

            ZStack(alignment: .bottom) {
                theme.bg.ignoresSafeArea()

                if let token, let fullURL {
                    BlossomWKWebView(
                        url: fullURL,
                        token: token,
                        themePresetID: theme.preset.rawValue,
                        locale: webLocale,
                        bgColor: theme.uiBgColor,
                        reloadCounter: reloadCounter,
                        onLoadingChanged: { loading in
                            isLoading = loading
                        },
                        onError: { problem in
                            if !problems.contains(problem) {
                                problems.append(problem)
                            }
                        },
                        onOpen: { kind, id in
                            switch kind {
                            case "note":
                                onOpenNote(id)
                            case "knowledge":
                                Task {
                                    knowledgeSheet = try? await container.api.knowledgeItem(id: id)
                                }
                            default:
                                onOpenEntity(id)
                            }
                        },
                        onExpired: {
                            Task {
                                if let fresh = try? await auth.accessToken(forceRefresh: true) {
                                    self.token = fresh
                                    self.reloadCounter += 1
                                }
                            }
                        }
                    )
                }

                if isLoading && problems.isEmpty {
                    ProgressView()
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                }

                if !problems.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(L10n.string("web.error.title"))
                            .font(.system(size: 12, weight: .bold, design: .monospaced))
                            .foregroundStyle(theme.danger)
                        ForEach(problems.suffix(4), id: \.self) { msg in
                            Text(msg)
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundStyle(theme.inkDim)
                        }
                        HStack(spacing: 8) {
                            Button(L10n.string("common.reload").uppercased()) {
                                problems.removeAll()
                                reloadCounter += 1
                            }
                            .buttonStyle(TerminalButtonStyle(variant: .secondary))

                            Button(L10n.string("web.open_safari").uppercased()) {
                                showSafari = true
                            }
                            .buttonStyle(TerminalButtonStyle(variant: .ghost))
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .terminalCard(background: theme.surface, border: theme.danger, padding: 12)
                    .padding(12)
                }
            }
        }
        .toolbar(.hidden, for: .navigationBar)
        .sheet(isPresented: $showSafari) {
            if let fullURL {
                SafariSheet(url: fullURL)
            }
        }
        .sheet(item: $knowledgeSheet) { item in
            NavigationStack {
                VStack(spacing: 0) {
                    TerminalTopBar(
                        title: BlossomFormatters.kindLabel(item.kind),
                        trailing: {
                            TerminalIconButton(systemName: "xmark") { knowledgeSheet = nil }
                        }
                    )
                    ScrollView {
                        VStack(alignment: .leading, spacing: 12) {
                            TerminalBadge(text: BlossomFormatters.kindLabel(item.kind), role: .knowledge)
                            Text(item.content)
                                .font(.system(size: 13, design: .monospaced))
                                .foregroundStyle(theme.ink)
                            if let ref = item.sourceRef, !ref.isEmpty {
                                Text(L10n.format("knowledge.source", ref))
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundStyle(theme.inkMuted)
                            }
                        }
                        .padding(16)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .background(TerminalDotGridBackground())
                }
                .toolbar(.hidden, for: .navigationBar)
            }
        }
        .task {
            token = try? await auth.accessToken(forceRefresh: false)
        }
    }
}

private struct SafariSheet: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> SFSafariViewController {
        SFSafariViewController(url: url)
    }

    func updateUIViewController(_ uiViewController: SFSafariViewController, context: Context) {}
}

private struct BlossomWKWebView: UIViewRepresentable {
    let url: URL
    let token: String
    let themePresetID: String
    let locale: String
    let bgColor: UIColor
    let reloadCounter: Int
    let onLoadingChanged: (Bool) -> Void
    let onError: (String) -> Void
    let onOpen: (String, String) -> Void
    let onExpired: () -> Void

    func makeCoordinator() -> Coordinator {
        Coordinator(self)
    }

    func makeUIView(context: Context) -> WKWebView {
        let contentController = WKUserContentController()
        contentController.add(context.coordinator, name: Coordinator.openHandler)
        contentController.add(context.coordinator, name: Coordinator.expiredHandler)
        contentController.addUserScript(Self.bridgeScript(token: token, themePresetID: themePresetID, locale: locale))

        let config = WKWebViewConfiguration()
        config.userContentController = contentController
        config.allowsInlineMediaPlayback = true

        let webView = WKWebView(frame: .zero, configuration: config)
        webView.isOpaque = false
        webView.backgroundColor = bgColor
        webView.scrollView.backgroundColor = bgColor
        webView.navigationDelegate = context.coordinator

        context.coordinator.lastReloadCounter = reloadCounter
        context.coordinator.lastToken = token
        context.coordinator.lastThemePresetID = themePresetID
        context.coordinator.lastURL = url
        webView.load(URLRequest(url: url))
        return webView
    }

    func updateUIView(_ webView: WKWebView, context: Context) {
        context.coordinator.parent = self
        webView.backgroundColor = bgColor
        webView.scrollView.backgroundColor = bgColor

        let tokenChanged = context.coordinator.lastToken != token
        let themeChanged = context.coordinator.lastThemePresetID != themePresetID
        let reloadRequested = context.coordinator.lastReloadCounter != reloadCounter
        let urlChanged = context.coordinator.lastURL != url

        if tokenChanged || themeChanged {
            let controller = webView.configuration.userContentController
            controller.removeAllUserScripts()
            controller.addUserScript(Self.bridgeScript(token: token, themePresetID: themePresetID, locale: locale))
            context.coordinator.lastToken = token
            context.coordinator.lastThemePresetID = themePresetID
        }

        if urlChanged || reloadRequested || tokenChanged || themeChanged {
            context.coordinator.lastReloadCounter = reloadCounter
            context.coordinator.lastURL = url
            onLoadingChanged(true)
            webView.load(URLRequest(url: url))
        }
    }

    static func dismantlingUIView(_ uiView: WKWebView, coordinator: Coordinator) {
        uiView.configuration.userContentController.removeScriptMessageHandler(forName: Coordinator.openHandler)
        uiView.configuration.userContentController.removeScriptMessageHandler(forName: Coordinator.expiredHandler)
    }

    private static func bridgeScript(token: String, themePresetID: String, locale: String) -> WKUserScript {
        let jsTokenLiteral = jsonLiteral(token)
        let jsThemeLiteral = jsonLiteral(themePresetID)
        let jsLocaleLiteral = jsonLiteral(locale)
        let source = """
        (function() {
          try {
            localStorage.setItem("blossom.theme_preset", \(jsThemeLiteral));
            localStorage.setItem("blossom_locale", \(jsLocaleLiteral));
          } catch (e) {}
          var _tok = \(jsTokenLiteral);
          window.BlossomApp = {
            token: function() { return _tok; },
            open: function(kind, id) {
              if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.\(Coordinator.openHandler)) {
                window.webkit.messageHandlers.\(Coordinator.openHandler).postMessage({ kind: String(kind || ""), id: String(id || "") });
              }
            },
            expired: function() {
              if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.\(Coordinator.expiredHandler)) {
                window.webkit.messageHandlers.\(Coordinator.expiredHandler).postMessage({});
              }
            }
          };
        })();
        """
        return WKUserScript(source: source, injectionTime: .atDocumentStart, forMainFrameOnly: true)
    }

    private static func jsonLiteral(_ value: String) -> String {
        let encodedData = (try? JSONEncoder().encode(value)) ?? Data("\"\"".utf8)
        return String(data: encodedData, encoding: .utf8) ?? "\"\""
    }

    @MainActor
    final class Coordinator: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
        static let openHandler = "blossomOpen"
        static let expiredHandler = "blossomExpired"

        var parent: BlossomWKWebView
        var lastReloadCounter: Int = 0
        var lastToken: String = ""
        var lastThemePresetID: String = ""
        var lastURL: URL?

        init(_ parent: BlossomWKWebView) {
            self.parent = parent
        }

        func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
            if message.name == Self.openHandler,
               let dict = message.body as? [String: Any],
               let kind = dict["kind"] as? String,
               let id = dict["id"] as? String {
                parent.onOpen(kind, id)
            } else if message.name == Self.expiredHandler {
                parent.onExpired()
            }
        }

        func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
            parent.onLoadingChanged(true)
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            parent.onLoadingChanged(false)
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            parent.onLoadingChanged(false)
            parent.onError(error.localizedDescription)
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
            parent.onLoadingChanged(false)
            parent.onError(error.localizedDescription)
        }

        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationResponse: WKNavigationResponse,
            decisionHandler: @escaping @MainActor @Sendable (WKNavigationResponsePolicy) -> Void
        ) {
            if let http = navigationResponse.response as? HTTPURLResponse, http.statusCode >= 400 {
                if http.statusCode == 503 {
                    parent.onError(L10n.string("web.not_built"))
                } else {
                    parent.onError("HTTP \(http.statusCode)")
                }
            }
            decisionHandler(.allow)
        }

        func webView(
            _ webView: WKWebView,
            decidePolicyFor navigationAction: WKNavigationAction,
            decisionHandler: @escaping @MainActor @Sendable (WKNavigationActionPolicy) -> Void
        ) {
            guard let target = navigationAction.request.url else {
                decisionHandler(.allow)
                return
            }
            let sameOrigin = target.scheme == parent.url.scheme &&
                target.host == parent.url.host &&
                target.port == parent.url.port
            if sameOrigin {
                decisionHandler(.allow)
            } else {
                UIApplication.shared.open(target)
                decisionHandler(.cancel)
            }
        }
    }
}
