import SwiftUI

struct GraphConfigSheet: View {
    @Bindable var settings: GraphVisualSettings
    let onStyleChanged: () -> Void
    let onRelayoutNeeded: () -> Void

    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    private let columns = [
        GridItem(.flexible(), spacing: 10),
        GridItem(.flexible(), spacing: 10),
    ]

    var body: some View {
        VStack(spacing: 0) {
            TerminalTopBar(
                title: L10n.string("graph.config.title"),
                trailing: {
                    HStack(spacing: 6) {
                        TerminalIconButton(systemName: "arrow.counterclockwise") {
                            settings.reset()
                            onRelayoutNeeded()
                        }
                        TerminalIconButton(systemName: "xmark") {
                            dismiss()
                        }
                    }
                }
            )

            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            TerminalSectionHeader(title: L10n.string("graph.config.presets"))
                            Spacer()
                            Text(L10n.string("graph.config.presets_sub"))
                                .font(.system(size: 10, design: .monospaced))
                                .foregroundStyle(theme.inkMuted)
                        }

                        LazyVGrid(columns: columns, spacing: 8) {
                            ForEach(GraphVisualPresetID.allCases) { preset in
                                presetCard(preset)
                            }
                        }
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        TerminalSectionHeader(title: L10n.string("graph.config.display"))

                        VStack(spacing: 0) {
                            toggleRow(
                                label: L10n.string("graph.config.clouds"),
                                isOn: Binding(
                                    get: { settings.config.showClouds },
                                    set: { settings.config.showClouds = $0; onStyleChanged() }
                                )
                            )
                            Rectangle().fill(theme.border).frame(height: 1)
                            toggleRow(
                                label: L10n.string("graph.config.threads"),
                                isOn: Binding(
                                    get: { settings.config.showThreads },
                                    set: { settings.config.showThreads = $0; onStyleChanged() }
                                )
                            )
                            Rectangle().fill(theme.border).frame(height: 1)
                            toggleRow(
                                label: L10n.string("graph.config.labels"),
                                isOn: Binding(
                                    get: { settings.config.showLabels },
                                    set: { settings.config.showLabels = $0; onStyleChanged() }
                                )
                            )
                            Rectangle().fill(theme.border).frame(height: 1)
                            toggleRow(
                                label: L10n.string("graph.config.edges"),
                                isOn: Binding(
                                    get: { settings.config.showEdges },
                                    set: { settings.config.showEdges = $0; onStyleChanged() }
                                )
                            )
                            Rectangle().fill(theme.border).frame(height: 1)
                            toggleRow(
                                label: L10n.string("graph.config.ring"),
                                isOn: Binding(
                                    get: { settings.config.ringLayout },
                                    set: { settings.config.ringLayout = $0; onRelayoutNeeded() }
                                )
                            )
                        }
                        .background(theme.surface)
                        .overlay(Rectangle().stroke(theme.border, lineWidth: 1))
                    }

                    VStack(alignment: .leading, spacing: 8) {
                        TerminalSectionHeader(title: L10n.string("graph.config.tuning"))

                        VStack(spacing: 12) {
                            sliderRow(
                                label: L10n.string("graph.config.node_scale"),
                                value: Binding(
                                    get: { Double(settings.config.nodeScale) },
                                    set: { settings.config.nodeScale = Float($0); onStyleChanged() }
                                ),
                                range: 0.4...2.0
                            )
                            Rectangle().fill(theme.border).frame(height: 1)
                            sliderRow(
                                label: L10n.string("graph.config.edge_opacity"),
                                value: Binding(
                                    get: { Double(settings.config.edgeOpacity) },
                                    set: { settings.config.edgeOpacity = Float($0); onStyleChanged() }
                                ),
                                range: 0.05...0.95
                            )
                            Rectangle().fill(theme.border).frame(height: 1)
                            sliderRow(
                                label: L10n.string("graph.config.spacing"),
                                value: Binding(
                                    get: { Double(settings.config.clusterSpacing) },
                                    set: { settings.config.clusterSpacing = Float($0) }
                                ),
                                range: 0.6...1.8,
                                onEditingChanged: { editing in
                                    if !editing { onRelayoutNeeded() }
                                }
                            )
                        }
                        .padding(12)
                        .background(theme.surface)
                        .overlay(Rectangle().stroke(theme.border, lineWidth: 1))
                    }
                }
                .padding(14)
            }
            .background(TerminalDotGridBackground())
        }
    }

    private func presetCard(_ preset: GraphVisualPresetID) -> some View {
        let selected = settings.config.preset == preset
        let prevRing = settings.config.ringLayout
        let prevSpacing = settings.config.clusterSpacing

        return Button {
            settings.applyPreset(preset)
            if settings.config.ringLayout != prevRing || settings.config.clusterSpacing != prevSpacing {
                onRelayoutNeeded()
            } else {
                onStyleChanged()
            }
        } label: {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 3) {
                    ForEach(Array(preset.swatchHexes.enumerated()), id: \.offset) { idx, hex in
                        Rectangle()
                            .fill(Color(hex: hex))
                            .frame(width: idx == 0 ? 22 : nil, height: 10)
                            .frame(maxWidth: idx == 0 ? 22 : .infinity)
                            .overlay(Rectangle().stroke(theme.border, lineWidth: 0.5))
                    }
                }

                HStack(spacing: 4) {
                    Text(preset.title)
                        .font(.system(size: 10.5, weight: .bold, design: .monospaced))
                        .foregroundStyle(selected ? theme.focus : theme.ink)
                        .lineLimit(1)
                        .minimumScaleFactor(0.8)
                    Spacer(minLength: 2)
                    if selected {
                        Image(systemName: "checkmark")
                            .font(.system(size: 10, weight: .bold))
                            .foregroundStyle(theme.focus)
                    }
                }

                Text(L10n.string(preset.subtitleKey))
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundStyle(theme.inkDim)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(10)
            .frame(maxWidth: .infinity, minHeight: 82, alignment: .topLeading)
            .background(selected ? theme.focusBg : theme.surface)
            .overlay(Rectangle().stroke(selected ? theme.focus : theme.border, lineWidth: 1))
        }
        .buttonStyle(.plain)
    }

    private func toggleRow(label: String, isOn: Binding<Bool>) -> some View {
        Toggle(isOn: isOn) {
            Text(label)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(theme.ink)
        }
        .tint(theme.focus)
        .padding(.horizontal, 12)
        .padding(.vertical, 9)
    }

    private func sliderRow(
        label: String,
        value: Binding<Double>,
        range: ClosedRange<Double>,
        onEditingChanged: ((Bool) -> Void)? = nil
    ) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(label)
                    .font(.system(size: 11.5, design: .monospaced))
                    .foregroundStyle(theme.ink)
                Spacer()
                Text(String(format: "%.2f", value.wrappedValue))
                    .font(.system(size: 11, weight: .bold, design: .monospaced))
                    .foregroundStyle(theme.focus)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(theme.bg)
                    .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))
            }
            Slider(value: value, in: range, onEditingChanged: { editing in
                onEditingChanged?(editing)
            })
            .tint(theme.focus)
        }
    }
}
