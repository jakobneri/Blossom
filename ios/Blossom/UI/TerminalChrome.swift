import SwiftUI

/// 16x16 terminal dot-grid backdrop matching `web/src/terminal.css`.
struct TerminalDotGridBackground: View {
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        ZStack {
            theme.bg.ignoresSafeArea()
            Canvas { context, size in
                let step: CGFloat = 16
                let dotSize: CGFloat = 1.6
                let dotColor = theme.dot
                var y: CGFloat = 8
                while y < size.height {
                    var x: CGFloat = 8
                    while x < size.width {
                        context.fill(
                            Path(ellipseIn: CGRect(x: x, y: y, width: dotSize, height: dotSize)),
                            with: .color(dotColor)
                        )
                        x += step
                    }
                    y += step
                }
            }
            .ignoresSafeArea()
            .allowsHitTesting(false)
        }
    }
}

struct TerminalSectionHeader: View {
    let title: String
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        Text("── \(title.uppercased())")
            .font(.system(size: 11, weight: .bold, design: .monospaced))
            .tracking(0.8)
            .foregroundStyle(theme.inkMuted)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

enum TerminalRole: Sendable {
    case neutral, focus, note, knowledge, code, entity, ok, warn, meta, danger

    @MainActor
    func colors(in theme: BlossomTheme) -> (fg: Color, border: Color, bg: Color) {
        switch self {
        case .neutral: return (theme.inkDim, theme.borderHi, theme.raised)
        case .focus: return (theme.focus, theme.focus, theme.focusBg)
        case .note: return (theme.note, theme.note, theme.noteBg)
        case .knowledge: return (theme.knowledge, theme.knowledge, theme.knowledgeBg)
        case .code: return (theme.code, theme.code, theme.codeBg)
        case .entity: return (theme.ok, theme.ok, theme.okBg)
        case .ok: return (theme.ok, theme.ok, theme.okBg)
        case .warn: return (theme.warn, theme.warn, theme.warnBg)
        case .meta: return (theme.meta, theme.meta, theme.metaBg)
        case .danger: return (theme.danger, theme.danger, theme.dangerBg)
        }
    }
}

struct TerminalBadge: View {
    let text: String
    var role: TerminalRole = .neutral
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        let c = role.colors(in: theme)
        Text(text.uppercased())
            .font(.system(size: 10.5, weight: .medium, design: .monospaced))
            .tracking(0.4)
            .foregroundStyle(c.fg)
            .padding(.horizontal, 6)
            .padding(.vertical, 3)
            .background(c.bg)
            .overlay(Rectangle().stroke(c.border, lineWidth: 1))
    }
}

struct TerminalIconButton: View {
    let systemName: String
    var role: TerminalRole = .neutral
    var size: CGFloat = 30
    let action: () -> Void

    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        let c = role.colors(in: theme)
        Button(action: action) {
            Image(systemName: systemName)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(role == .neutral ? theme.ink : c.fg)
                .frame(width: size, height: size)
                .background(role == .neutral ? theme.raised : c.bg)
                .overlay(Rectangle().stroke(role == .neutral ? theme.borderHi : c.border, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }
}

/// Reactive sharp 0px top header bar that updates instantly on theme change (zero iOS glass circles).
struct TerminalTopBar<Leading: View, Trailing: View>: View {
    let title: String
    var showBack: Bool = false
    var onBack: (() -> Void)? = nil
    @ViewBuilder var leading: () -> Leading
    @ViewBuilder var trailing: () -> Trailing

    @Environment(BlossomTheme.self) private var theme

    init(
        title: String,
        showBack: Bool = false,
        onBack: (() -> Void)? = nil,
        @ViewBuilder leading: @escaping () -> Leading = { EmptyView() },
        @ViewBuilder trailing: @escaping () -> Trailing = { EmptyView() }
    ) {
        self.title = title
        self.showBack = showBack
        self.onBack = onBack
        self.leading = leading
        self.trailing = trailing
    }

    var body: some View {
        HStack(spacing: 10) {
            if showBack, let onBack {
                TerminalIconButton(systemName: "chevron.left", action: onBack)
            }
            leading()
            Text(title.uppercased())
                .font(.system(size: 14, weight: .bold, design: .monospaced))
                .tracking(1.1)
                .foregroundStyle(theme.ink)
                .lineLimit(1)
            Spacer(minLength: 4)
            trailing()
        }
        .padding(.horizontal, 12)
        .frame(height: 46)
        .background(theme.panel.ignoresSafeArea(edges: .top))
        .overlay(alignment: .bottom) {
            Rectangle().fill(theme.borderHi).frame(height: 1)
        }
    }
}

struct TerminalToastBanner: View {
    let message: String
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        HStack(spacing: 8) {
            Text("» \(message)")
                .font(.system(size: 11.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(theme.ok)
                .lineLimit(1)
            Spacer()
        }
        .padding(.horizontal, 12)
        .frame(height: 28)
        .background(theme.panel)
        .overlay(alignment: .top) {
            Rectangle().fill(theme.ok).frame(height: 1)
        }
    }
}

struct TerminalButtonStyle: ButtonStyle {
    enum Variant {
        case primary, secondary, ghost, danger, active
    }

    var variant: Variant = .secondary
    var fullWidth = false
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        let palette = colors(pressed: configuration.isPressed)
        configuration.label
            .font(.system(size: 12, weight: .semibold, design: .monospaced))
            .foregroundStyle(palette.fg)
            .frame(maxWidth: fullWidth ? .infinity : nil)
            .padding(.horizontal, 12)
            .frame(height: 36)
            .background(palette.bg)
            .overlay(Rectangle().stroke(palette.border, lineWidth: 1))
            .opacity(isEnabled ? 1.0 : 0.45)
    }

    private func colors(pressed: Bool) -> (fg: Color, bg: Color, border: Color) {
        switch variant {
        case .primary:
            return (theme.ctaFg, pressed ? theme.ctaBg.opacity(0.85) : theme.ctaBg, theme.ctaBg)
        case .secondary:
            return (theme.ink, pressed ? theme.hover : theme.raised, theme.borderHi)
        case .ghost:
            return (theme.inkDim, pressed ? theme.surface : .clear, theme.border)
        case .danger:
            return (pressed ? theme.onSolid : theme.danger, pressed ? theme.danger : theme.dangerBg, theme.danger)
        case .active:
            return (theme.focus, theme.focusBg, theme.focus)
        }
    }
}

struct TerminalPanelModifier: ViewModifier {
    var background: Color?
    var border: Color?
    var padding: CGFloat = 12
    @Environment(BlossomTheme.self) private var theme

    func body(content: Content) -> some View {
        content
            .padding(padding)
            .background(background ?? theme.surface)
            .overlay(Rectangle().stroke(border ?? theme.border, lineWidth: 1))
    }
}

extension View {
    func terminalCard(background: Color? = nil, border: Color? = nil, padding: CGFloat = 12) -> some View {
        modifier(TerminalPanelModifier(background: background, border: border, padding: padding))
    }
}
