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
        formatter.dateTimeStyle = .named
        // Clamp small clock skew between server and Mac: never show "in 0 s".
        let date = min(Date(timeIntervalSince1970: TimeInterval(ms) / 1000.0), now)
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

    /// Caps reading width on wide Mac windows and centres the column.
    func blossomReadableWidth(_ maxWidth: CGFloat = 760) -> some View {
        frame(maxWidth: maxWidth, alignment: .leading)
            .frame(maxWidth: .infinity)
    }
}

// MARK: - Inset-grouped cards
//
// macOS has no `.insetGrouped` list style. These helpers rebuild the iOS look (rounded slate
// cards, hairline separators, chevrons) so both apps read the same.

struct CardList<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                content
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 18)
            .blossomReadableWidth()
        }
        .background(theme.backgroundGradient.ignoresSafeArea())
    }
}

struct CardSection<Content: View>: View {
    var header: String?
    @ViewBuilder let content: Content
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let header {
                Text(header.uppercased())
                    .font(.caption.weight(.medium))
                    .foregroundStyle(theme.muted)
                    .padding(.leading, 14)
            }
            VStack(alignment: .leading, spacing: 0) {
                content
            }
            .background(theme.slate.opacity(0.6), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
    }
}

/// One card row. `showsDivider` draws the hairline below it, as in an iOS grouped list.
struct CardRow<Label: View>: View {
    var showsDivider = true
    var chevron = false
    @ViewBuilder let label: Label
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                label
                Spacer(minLength: 8)
                if chevron {
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(theme.muted.opacity(0.7))
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())

            if showsDivider {
                Rectangle()
                    .fill(theme.line.opacity(0.7))
                    .frame(height: 0.5)
                    .padding(.leading, 14)
            }
        }
    }
}

/// Highlights a card row on hover and press, the Mac stand-in for the iOS tap highlight.
struct CardRowButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        HoverRow(configuration: configuration)
    }

    private struct HoverRow: View {
        let configuration: ButtonStyleConfiguration
        @State private var hovering = false
        @Environment(BlossomTheme.self) private var theme

        var body: some View {
            configuration.label
                .background(
                    theme.slateHigh.opacity(configuration.isPressed ? 0.9 : (hovering ? 0.55 : 0))
                )
                .onHover { hovering = $0 }
        }
    }
}

/// A card row that pushes `route` onto the current navigation stack.
struct CardLink<Label: View>: View {
    let route: BlossomRoute
    var showsDivider = true
    @ViewBuilder let label: Label

    var body: some View {
        NavigationLink(value: route) {
            CardRow(showsDivider: showsDivider, chevron: true) { label }
        }
        .buttonStyle(CardRowButtonStyle())
    }
}

/// A card row that runs an action instead of navigating.
struct CardButton<Label: View>: View {
    var showsDivider = true
    let action: () -> Void
    @ViewBuilder let label: Label

    var body: some View {
        Button(action: action) {
            CardRow(showsDivider: showsDivider) { label }
        }
        .buttonStyle(CardRowButtonStyle())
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

/// Read-only knowledge detail, used by search results and the embedded web views.
struct KnowledgeDetailSheet: View {
    let item: Knowledge
    let onClose: () -> Void
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(BlossomFormatters.kindLabel(item.kind))
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(theme.rose)
                    Text(item.content)
                        .foregroundStyle(theme.ink)
                        .textSelection(.enabled)
                    if let ref = item.sourceRef, !ref.isEmpty {
                        Text(L10n.format("knowledge.source", ref))
                            .font(.caption)
                            .foregroundStyle(theme.muted)
                    }
                }
                .padding(20)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .background(theme.backgroundGradient.ignoresSafeArea())
            .navigationTitle(BlossomFormatters.kindLabel(item.kind))
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(L10n.string("common.close"), action: onClose)
                }
            }
        }
        .frame(minWidth: 440, idealWidth: 520, minHeight: 280, idealHeight: 360)
    }
}
