import SwiftUI

enum BlossomRoute: Hashable {
    case folder(String)
    case note(String)
    case search(String)
    case stats
    case appearance
    case codeList
    case code(id: String, symbol: String?)
    case entity(String)
}

enum BlossomFormatters {
    static func relativeTime(fromMs ms: Int64, now: Date = .now) -> String {
        guard ms > 0 else { return "" }
        let formatter = RelativeDateTimeFormatter()
        formatter.unitsStyle = .abbreviated
        let date = Date(timeIntervalSince1970: TimeInterval(ms) / 1000.0)
        return formatter.localizedString(for: date, relativeTo: now)
    }

    static func parseTags(_ raw: String) -> [String] {
        var seen = Set<String>()
        var result: [String] = []
        for token in raw.components(separatedBy: CharacterSet(charactersIn: ", \n\t")) {
            var cleaned = token.trimmingCharacters(in: .whitespacesAndNewlines)
            while cleaned.hasPrefix("#") {
                cleaned.removeFirst()
            }
            guard !cleaned.isEmpty, seen.insert(cleaned).inserted else { continue }
            result.append(cleaned)
        }
        return result
    }

    static func titleFromBody(_ body: String) -> String {
        let lines = body.split(separator: "\n", omittingEmptySubsequences: false)
        for raw in lines {
            let stripped = raw
                .trimmingCharacters(in: .whitespacesAndNewlines)
                .drop(while: { $0 == "#" || $0 == " " })
            let line = String(stripped)
            guard !line.isEmpty else { continue }
            if let url = URL(string: line),
               let scheme = url.scheme?.lowercased(),
               (scheme == "http" || scheme == "https"),
               let host = url.host {
                let cleanHost = host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
                return String(cleanHost.prefix(60))
            }
            return String(line.prefix(60))
        }
        return L10n.string("note.untitled")
    }

    static func kindLabel(_ kind: String) -> String {
        switch kind {
        case "fact": return L10n.string("knowledge.kind.fact")
        case "preference": return L10n.string("knowledge.kind.preference")
        case "reference": return L10n.string("knowledge.kind.reference")
        case "summary": return L10n.string("knowledge.kind.summary")
        default: return kind.capitalized
        }
    }
}

struct ToastModifier: ViewModifier {
    @Binding var message: String?
    @Environment(BlossomTheme.self) private var theme

    func body(content: Content) -> some View {
        content.overlay(alignment: .bottom) {
            if let message {
                Text(message)
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(theme.ink)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .background(theme.slateHigh, in: Capsule())
                    .overlay(Capsule().stroke(theme.rose.opacity(0.4), lineWidth: 1))
                    .shadow(color: .black.opacity(0.35), radius: 10, y: 4)
                    .padding(.bottom, 16)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.easeInOut(duration: 0.2), value: message)
        .task(id: message) {
            guard message != nil else { return }
            try? await Task.sleep(for: .seconds(2.4))
            message = nil
        }
    }
}

extension View {
    func blossomToast(_ message: Binding<String?>) -> some View {
        modifier(ToastModifier(message: message))
    }

    func blossomListSurface(_ theme: BlossomTheme) -> some View {
        scrollContentBackground(.hidden)
            .background(theme.backgroundGradient.ignoresSafeArea())
    }
}

struct ErrorRetryView: View {
    let message: String
    let retry: () -> Void
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        VStack(spacing: 12) {
            Image(systemName: "exclamationmark.triangle")
                .font(.title2)
                .foregroundStyle(theme.danger)
            Text(message)
                .font(.body)
                .foregroundStyle(theme.muted)
                .multilineTextAlignment(.center)
            Button(L10n.string("common.retry"), action: retry)
                .buttonStyle(.bordered)
                .tint(theme.rose)
        }
        .padding(32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct FlowLayout: Layout {
    var spacing: CGFloat = 6

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let maxWidth = proposal.width ?? .infinity
        var x: CGFloat = 0
        var y: CGFloat = 0
        var rowHeight: CGFloat = 0

        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > 0 && x + size.width > maxWidth {
                x = 0
                y += rowHeight + spacing
                rowHeight = 0
            }
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
        }
        return CGSize(width: maxWidth.isFinite ? maxWidth : x, height: y + rowHeight)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        var y = bounds.minY
        var rowHeight: CGFloat = 0

        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > bounds.minX && x + size.width > bounds.maxX {
                x = bounds.minX
                y += rowHeight + spacing
                rowHeight = 0
            }
            subview.place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(size))
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
        }
    }
}
