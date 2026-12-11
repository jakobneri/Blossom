import Foundation
import Observation
import SwiftUI
import UIKit

enum ThemePresetID: String, CaseIterable, Codable, Identifiable, Sendable {
    case synth_terminal
    case blossom_rose
    case gruvbox_pixel
    case tokyo_night
    case drafting_paper

    var id: String { rawValue }

    var palette: TerminalPalette {
        TerminalPalette.preset(self)
    }

    func next() -> ThemePresetID {
        let all = Self.allCases
        guard let idx = all.firstIndex(of: self) else { return .synth_terminal }
        return all[(idx + 1) % all.count]
    }
}

struct TerminalPalette: Equatable, Sendable {
    let id: ThemePresetID
    let name: String
    let subtitleKey: String
    let isLight: Bool

    let bgHex: UInt32
    let panelHex: UInt32
    let surfaceHex: UInt32
    let raisedHex: UInt32
    let hoverHex: UInt32
    let borderHex: UInt32
    let borderHiHex: UInt32
    let dotHex: UInt32
    let dotAlpha: Double

    let inkHex: UInt32
    let inkDimHex: UInt32
    let inkMutedHex: UInt32

    let focusHex: UInt32
    let focusBgAlpha: Double
    let onFocusHex: UInt32
    let onSolidHex: UInt32

    let ctaBgHex: UInt32
    let ctaFgHex: UInt32

    let knowledgeHex: UInt32
    let knowledgeBgAlpha: Double

    let noteHex: UInt32
    let noteBgAlpha: Double

    let okHex: UInt32
    let okBgAlpha: Double

    let codeHex: UInt32
    let codeBgAlpha: Double

    let warnHex: UInt32
    let warnBgAlpha: Double

    let metaHex: UInt32
    let metaBgAlpha: Double

    let dangerHex: UInt32
    let dangerBgAlpha: Double

    var bg: Color { Color(hex: bgHex) }
    var panel: Color { Color(hex: panelHex) }
    var surface: Color { Color(hex: surfaceHex) }
    var raised: Color { Color(hex: raisedHex) }
    var hover: Color { Color(hex: hoverHex) }
    var border: Color { Color(hex: borderHex) }
    var borderHi: Color { Color(hex: borderHiHex) }
    var dot: Color { Color(hex: dotHex, alpha: dotAlpha) }

    var ink: Color { Color(hex: inkHex) }
    var inkDim: Color { Color(hex: inkDimHex) }
    var inkMuted: Color { Color(hex: inkMutedHex) }

    var focus: Color { Color(hex: focusHex) }
    var focusBg: Color { Color(hex: focusHex, alpha: focusBgAlpha) }
    var onFocus: Color { Color(hex: onFocusHex) }
    var onSolid: Color { Color(hex: onSolidHex) }

    var ctaBg: Color { Color(hex: ctaBgHex) }
    var ctaFg: Color { Color(hex: ctaFgHex) }

    var knowledge: Color { Color(hex: knowledgeHex) }
    var knowledgeBg: Color { Color(hex: knowledgeHex, alpha: knowledgeBgAlpha) }

    var note: Color { Color(hex: noteHex) }
    var noteBg: Color { Color(hex: noteHex, alpha: noteBgAlpha) }

    var ok: Color { Color(hex: okHex) }
    var okBg: Color { Color(hex: okHex, alpha: okBgAlpha) }

    var code: Color { Color(hex: codeHex) }
    var codeBg: Color { Color(hex: codeHex, alpha: codeBgAlpha) }

    var warn: Color { Color(hex: warnHex) }
    var warnBg: Color { Color(hex: warnHex, alpha: warnBgAlpha) }

    var meta: Color { Color(hex: metaHex) }
    var metaBg: Color { Color(hex: metaHex, alpha: metaBgAlpha) }

    var danger: Color { Color(hex: dangerHex) }
    var dangerBg: Color { Color(hex: dangerHex, alpha: dangerBgAlpha) }

    var swatchColors: [Color] {
        [bg, focus, knowledge, note, ok, code]
    }

    static func preset(_ id: ThemePresetID) -> TerminalPalette {
        switch id {
        case .synth_terminal: return synthTerminal
        case .blossom_rose: return blossomRose
        case .gruvbox_pixel: return gruvboxPixel
        case .tokyo_night: return tokyoNight
        case .drafting_paper: return draftingPaper
        }
    }

    static let synthTerminal = TerminalPalette(
        id: .synth_terminal,
        name: "SYNTH TERMINAL",
        subtitleKey: "theme.synth_terminal.sub",
        isLight: false,
        bgHex: 0x0C0E14,
        panelHex: 0x11141D,
        surfaceHex: 0x161B26,
        raisedHex: 0x1D2433,
        hoverHex: 0x252E42,
        borderHex: 0x273043,
        borderHiHex: 0x3B4863,
        dotHex: 0xA5B4D2,
        dotAlpha: 0.085,
        inkHex: 0xEDF1F8,
        inkDimHex: 0xA8B3C7,
        inkMutedHex: 0x7D8AA1,
        focusHex: 0x818CF8,
        focusBgAlpha: 0.13,
        onFocusHex: 0x0B0E17,
        onSolidHex: 0x090B0E,
        ctaBgHex: 0xEDF1F8,
        ctaFgHex: 0x0C0E14,
        knowledgeHex: 0xC084FC,
        knowledgeBgAlpha: 0.13,
        noteHex: 0x38BDF8,
        noteBgAlpha: 0.13,
        okHex: 0x22D37E,
        okBgAlpha: 0.12,
        codeHex: 0xF97316,
        codeBgAlpha: 0.13,
        warnHex: 0xF5B731,
        warnBgAlpha: 0.13,
        metaHex: 0xE2BC7A,
        metaBgAlpha: 0.12,
        dangerHex: 0xF45B69,
        dangerBgAlpha: 0.13
    )

    static let blossomRose = TerminalPalette(
        id: .blossom_rose,
        name: "BLOSSOM ROSE",
        subtitleKey: "theme.blossom_rose.sub",
        isLight: false,
        bgHex: 0x0D0F15,
        panelHex: 0x121520,
        surfaceHex: 0x161925,
        raisedHex: 0x1E2231,
        hoverHex: 0x272C3F,
        borderHex: 0x2C3144,
        borderHiHex: 0x424965,
        dotHex: 0xF28DB2,
        dotAlpha: 0.09,
        inkHex: 0xE8E9F0,
        inkDimHex: 0xB4B8CB,
        inkMutedHex: 0x888EA6,
        focusHex: 0xF28DB2,
        focusBgAlpha: 0.14,
        onFocusHex: 0x1A0B12,
        onSolidHex: 0x0D0F15,
        ctaBgHex: 0xF28DB2,
        ctaFgHex: 0x1A0B12,
        knowledgeHex: 0xC084FC,
        knowledgeBgAlpha: 0.13,
        noteHex: 0x8FC8FF,
        noteBgAlpha: 0.13,
        okHex: 0x8FE3B0,
        okBgAlpha: 0.12,
        codeHex: 0xF2B880,
        codeBgAlpha: 0.13,
        warnHex: 0xFFD27A,
        warnBgAlpha: 0.13,
        metaHex: 0xFBD3E0,
        metaBgAlpha: 0.12,
        dangerHex: 0xFF7A85,
        dangerBgAlpha: 0.13
    )

    static let gruvboxPixel = TerminalPalette(
        id: .gruvbox_pixel,
        name: "GRUVBOX PIXEL",
        subtitleKey: "theme.gruvbox_pixel.sub",
        isLight: false,
        bgHex: 0x161412,
        panelHex: 0x1D1B18,
        surfaceHex: 0x25221E,
        raisedHex: 0x302B26,
        hoverHex: 0x3C3630,
        borderHex: 0x3C352E,
        borderHiHex: 0x574D43,
        dotHex: 0xEBDBB2,
        dotAlpha: 0.075,
        inkHex: 0xF2E5BC,
        inkDimHex: 0xC7B899,
        inkMutedHex: 0x9B8D76,
        focusHex: 0x83A598,
        focusBgAlpha: 0.14,
        onFocusHex: 0x161412,
        onSolidHex: 0x161412,
        ctaBgHex: 0xF2E5BC,
        ctaFgHex: 0x161412,
        knowledgeHex: 0xD3869B,
        knowledgeBgAlpha: 0.14,
        noteHex: 0x6CB6C8,
        noteBgAlpha: 0.14,
        okHex: 0xA9B665,
        okBgAlpha: 0.14,
        codeHex: 0xFE8019,
        codeBgAlpha: 0.14,
        warnHex: 0xFABD2F,
        warnBgAlpha: 0.14,
        metaHex: 0xD8A657,
        metaBgAlpha: 0.13,
        dangerHex: 0xFB4934,
        dangerBgAlpha: 0.14
    )

    static let tokyoNight = TerminalPalette(
        id: .tokyo_night,
        name: "TOKYO NIGHT",
        subtitleKey: "theme.tokyo_night.sub",
        isLight: false,
        bgHex: 0x0E111B,
        panelHex: 0x131724,
        surfaceHex: 0x181D2E,
        raisedHex: 0x20273D,
        hoverHex: 0x29324E,
        borderHex: 0x29314A,
        borderHiHex: 0x3E4A6E,
        dotHex: 0x7AA2F7,
        dotAlpha: 0.085,
        inkHex: 0xE4ECFA,
        inkDimHex: 0xA4B1D0,
        inkMutedHex: 0x7A88A8,
        focusHex: 0x7AA2F7,
        focusBgAlpha: 0.14,
        onFocusHex: 0x0B0F1A,
        onSolidHex: 0x0B0F1A,
        ctaBgHex: 0x7AA2F7,
        ctaFgHex: 0x0B0F1A,
        knowledgeHex: 0xBB9AF7,
        knowledgeBgAlpha: 0.14,
        noteHex: 0x7DCFFF,
        noteBgAlpha: 0.13,
        okHex: 0x4FD6BE,
        okBgAlpha: 0.13,
        codeHex: 0xFF9E64,
        codeBgAlpha: 0.14,
        warnHex: 0xE0AF68,
        warnBgAlpha: 0.14,
        metaHex: 0xCFC9C2,
        metaBgAlpha: 0.11,
        dangerHex: 0xF7768E,
        dangerBgAlpha: 0.14
    )

    static let draftingPaper = TerminalPalette(
        id: .drafting_paper,
        name: "DRAFTING PAPER",
        subtitleKey: "theme.drafting_paper.sub",
        isLight: true,
        bgHex: 0xF3F1EA,
        panelHex: 0xEAE6DC,
        surfaceHex: 0xFAF8F3,
        raisedHex: 0xE4DFD3,
        hoverHex: 0xDAD4C5,
        borderHex: 0xCEC7B7,
        borderHiHex: 0xABA28E,
        dotHex: 0x171A21,
        dotAlpha: 0.085,
        inkHex: 0x171A21,
        inkDimHex: 0x444D5C,
        inkMutedHex: 0x626B7B,
        focusHex: 0x3B5BDB,
        focusBgAlpha: 0.11,
        onFocusHex: 0xFAF8F3,
        onSolidHex: 0xFAF8F3,
        ctaBgHex: 0x171A21,
        ctaFgHex: 0xFAF8F3,
        knowledgeHex: 0x8E3CE0,
        knowledgeBgAlpha: 0.11,
        noteHex: 0x0284C7,
        noteBgAlpha: 0.11,
        okHex: 0x0F8C58,
        okBgAlpha: 0.11,
        codeHex: 0xD9531E,
        codeBgAlpha: 0.11,
        warnHex: 0xB06D00,
        warnBgAlpha: 0.12,
        metaHex: 0x8A6526,
        metaBgAlpha: 0.11,
        dangerHex: 0xC92A38,
        dangerBgAlpha: 0.11
    )
}

@Observable
@MainActor
final class BlossomTheme {
    private(set) var preset: ThemePresetID
    private(set) var overrides: [String: Color] = [:]

    private let defaults: UserDefaults
    private static let presetStorageKey = "blossom.theme_preset"

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        if let raw = defaults.string(forKey: Self.presetStorageKey),
           let stored = ThemePresetID(rawValue: raw) {
            self.preset = stored
        } else {
            self.preset = .synth_terminal
        }
    }

    var palette: TerminalPalette { preset.palette }
    var isLight: Bool { palette.isLight }

    func selectPreset(_ id: ThemePresetID) {
        guard preset != id else { return }
        preset = id
        defaults.set(id.rawValue, forKey: Self.presetStorageKey)
    }

    func cyclePreset() {
        selectPreset(preset.next())
    }

    func applyOverrides(_ map: [String: Color]) {
        if map != overrides {
            overrides = map
        }
    }

    var bg: Color { pick("background", palette.bg) }
    var panel: Color { palette.panel }
    var surface: Color { pick("surface", palette.surface) }
    var raised: Color { pick("surface_2", palette.raised) }
    var hover: Color { palette.hover }
    var border: Color { pick("line", palette.border) }
    var borderHi: Color { palette.borderHi }
    var dot: Color { palette.dot }

    var ink: Color { pick("text", palette.ink) }
    var inkDim: Color { palette.inkDim }
    var inkMuted: Color { pick("muted", palette.inkMuted) }

    var focus: Color { pick("accent", palette.focus) }
    var focusBg: Color {
        if let custom = overrides["ui.colors.accent"] {
            return custom.opacity(0.14)
        }
        return palette.focusBg
    }
    var onFocus: Color { palette.onFocus }
    var onSolid: Color { palette.onSolid }

    var ctaBg: Color { palette.ctaBg }
    var ctaFg: Color { palette.ctaFg }

    var knowledge: Color { palette.knowledge }
    var knowledgeBg: Color { palette.knowledgeBg }

    var note: Color { palette.note }
    var noteBg: Color { palette.noteBg }

    var ok: Color { pick("ok", palette.ok) }
    var okBg: Color { palette.okBg }

    var code: Color { palette.code }
    var codeBg: Color { palette.codeBg }

    var warn: Color { pick("warn", palette.warn) }
    var warnBg: Color { palette.warnBg }

    var meta: Color { pick("accent_soft", palette.meta) }
    var metaBg: Color { palette.metaBg }

    var danger: Color { pick("danger", palette.danger) }
    var dangerBg: Color { palette.dangerBg }

    var uiBgColor: UIColor { UIColor(bg) }
    var uiPanelColor: UIColor { UIColor(panel) }
    var uiBorderColor: UIColor { UIColor(border) }
    var uiInkColor: UIColor { UIColor(ink) }
    var uiInkMutedColor: UIColor { UIColor(inkMuted) }
    var uiFocusColor: UIColor { UIColor(focus) }

    private func pick(_ key: String, _ fallback: Color) -> Color {
        overrides["ui.colors.\(key)"] ?? fallback
    }
}

@MainActor
final class UserSettingsSync {
    private let defaults: UserDefaults
    private let api: BlossomAPI
    private let theme: BlossomTheme

    private static let cacheKey = "blossom.user_settings_json"

    init(api: BlossomAPI, theme: BlossomTheme, defaults: UserDefaults = .standard) {
        self.api = api
        self.theme = theme
        self.defaults = defaults

        if let cached = defaults.data(forKey: Self.cacheKey),
           let colors = try? Self.parseUIColors(from: cached) {
            theme.applyOverrides(colors)
        }
    }

    func refresh() async {
        guard let data = try? await api.settingsRawData(),
              let colors = try? Self.parseUIColors(from: data) else {
            return
        }
        defaults.set(data, forKey: Self.cacheKey)
        theme.applyOverrides(colors)
    }

    func clear() {
        defaults.removeObject(forKey: Self.cacheKey)
        theme.applyOverrides([:])
    }

    /// Parses only explicitly modified `ui.colors.*` keys from `GET /api/v1/settings` (ADR 0012).
    static func parseUIColors(from data: Data) throws -> [String: Color] {
        guard let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              let changed = root["changed"] as? [String],
              let values = root["values"] as? [String: Any],
              let ui = values["ui"] as? [String: Any],
              let colors = ui["colors"] as? [String: Any] else {
            return [:]
        }

        var result: [String: Color] = [:]
        for key in changed where key.hasPrefix("ui.colors.") {
            let short = String(key.dropFirst("ui.colors.".count))
            if let hex = colors[short] as? String, let color = Color(hexString: hex) {
                result[key] = color
            }
        }
        return result
    }
}

extension Color {
    init(hex: UInt32, alpha: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: alpha)
    }

    init?(hexString: String) {
        let s = hexString.trimmingCharacters(in: .whitespacesAndNewlines)
        guard s.hasPrefix("#") else { return nil }
        let hex = String(s.dropFirst())
        guard hex.count == 6 || hex.count == 8, let raw = UInt64(hex, radix: 16) else {
            return nil
        }
        if hex.count == 6 {
            self.init(hex: UInt32(raw))
        } else {
            let rgb = UInt32((raw >> 8) & 0xFFFFFF)
            let a = Double(raw & 0xFF) / 255.0
            self.init(hex: rgb, alpha: a)
        }
    }
}
