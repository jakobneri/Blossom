import SwiftUI

struct ThemeSwatchesView: View {
    @Environment(BlossomTheme.self) private var theme

    private let columns = [
        GridItem(.flexible(), spacing: 10),
        GridItem(.flexible(), spacing: 10),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                TerminalSectionHeader(title: L10n.string("appearance.swatchesTitle"))
                Spacer()
                Text(L10n.string("appearance.swatchesSub"))
                    .font(.system(size: 10.5, design: .monospaced))
                    .foregroundStyle(theme.inkMuted)
            }

            LazyVGrid(columns: columns, spacing: 10) {
                ForEach(ThemePresetID.allCases) { presetID in
                    swatchCard(preset: presetID.palette)
                }
            }
        }
    }

    private func swatchCard(preset: TerminalPalette) -> some View {
        let selected = theme.preset == preset.id
        let colors = preset.swatchColors
        let modeText = preset.isLight ? L10n.string("cmd.badgeLight") : L10n.string("cmd.badgeDark")

        return Button {
            theme.selectPreset(preset.id)
        } label: {
            VStack(alignment: .leading, spacing: 7) {
                HStack(spacing: 3) {
                    ForEach(Array(colors.enumerated()), id: \.offset) { idx, col in
                        Rectangle()
                            .fill(col)
                            .frame(width: idx == 0 ? 22 : nil, height: 12)
                            .frame(maxWidth: idx == 0 ? 22 : .infinity)
                            .overlay(Rectangle().stroke(theme.border, lineWidth: 0.5))
                    }
                }

                HStack(spacing: 4) {
                    Text(preset.name)
                        .font(.system(size: 11, weight: .bold, design: .monospaced))
                        .foregroundStyle(selected ? theme.focus : theme.ink)
                        .lineLimit(1)
                        .minimumScaleFactor(0.8)
                    Spacer(minLength: 2)
                    if selected {
                        Image(systemName: "checkmark")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundStyle(theme.focus)
                    } else {
                        Text(modeText)
                            .font(.system(size: 9, design: .monospaced))
                            .foregroundStyle(theme.inkMuted)
                    }
                }

                Text(L10n.string(preset.subtitleKey))
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundStyle(theme.inkDim)
                    .lineLimit(1)
            }
            .padding(10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(selected ? theme.focusBg : theme.surface)
            .overlay(
                Rectangle().stroke(selected ? theme.focus : theme.border, lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
    }
}
