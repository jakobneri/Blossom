import Foundation
import Observation
import SwiftUI

@Observable
@MainActor
final class BlossomTheme {
    private(set) var overrides: [String: Color] = [:]

    func applyOverrides(_ map: [String: Color]) {
        if map != overrides {
            overrides = map
        }
    }

    var rose: Color { pick("accent", Color(hex: 0xF28DB2)) }
    var blush: Color { pick("accent_soft", Color(hex: 0xFBD3E0)) }
    var night: Color { pick("background", Color(hex: 0x0D0F15)) }
    var slate: Color { pick("surface", Color(hex: 0x232634)) }
    var slateLow: Color { pick("surface", Color(hex: 0x181B25)) }
    var slateHigh: Color { pick("surface_2", Color(hex: 0x2E3242)) }
    var muted: Color { pick("muted", Color(hex: 0x9AA0B4)) }
    var ink: Color { pick("text", Color(hex: 0xECEDF3)) }
    var line: Color { pick("line", Color(hex: 0x383C4E)) }
    var danger: Color { pick("danger", Color(hex: 0xF26B8A)) }

    var backgroundGradient: LinearGradient {
        LinearGradient(colors: [slate, night], startPoint: .top, endPoint: .bottom)
    }

    var roseGradient: LinearGradient {
        LinearGradient(colors: [.white, blush, rose], startPoint: .leading, endPoint: .trailing)
    }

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
