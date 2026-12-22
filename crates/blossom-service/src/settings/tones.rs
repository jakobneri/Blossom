//! Farbtöne der Felder (docs/neu/vertrag.md, „Felder“). Der Server rechnet verbindlich;
//! die Rechnung entspricht `fieldTones` im Web-Client (`web/src/neu/kern/farben.ts`),
//! der sie nur für die Vorschau nachbildet.

use serde::Serialize;

/// OKLCH: Helligkeit 0 bis 1, Buntheit, Farbton im Bogenmaß.
type Lch = [f64; 3];

/// Von Hand abgestimmte Töne der Startfarben: Tag groß, Abend, Abend groß.
const TUNED: &[(&str, [&str; 3])] = &[
    ("#b4c3d0", ["#bccad5", "#33485a", "#1f2d39"]),
    ("#ff5a36", ["#ffab90", "#a32d12", "#451c12"]),
    ("#1fa97c", ["#8ed2b0", "#0b6549", "#0e382b"]),
    ("#b79fff", ["#c9b9fc", "#5a3fb4", "#2c2252"]),
    ("#f7bccb", ["#f6c3d0", "#9b3a57", "#431f2b"]),
];

/// Fertig gerechnete Farben eines Felds für Tag und Abend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct FieldTones {
    pub day: String,
    pub day_large: String,
    pub evening: String,
    pub evening_large: String,
    pub text_day: String,
    pub text_evening: String,
}

/// Die vier Farbangaben eines Felds, wie sie in der Datei stehen.
pub struct FieldColors<'a> {
    pub color: &'a str,
    pub color_dark: &'a str,
    pub text: &'a str,
    pub text_dark: &'a str,
}

fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_gamma(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn linear_rgb(hex: &str) -> [f64; 3] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    [
        to_linear(f64::from(n >> 16) / 255.0),
        to_linear(f64::from((n >> 8) & 255) / 255.0),
        to_linear(f64::from(n & 255) / 255.0),
    ]
}

fn oklab(hex: &str) -> [f64; 3] {
    let [r, g, b] = linear_rgb(hex);
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_704_5 * b).cbrt();
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}

/// Abstand zweier Farben in OKLab.
pub fn oklab_distance(a: &str, b: &str) -> f64 {
    let (x, y) = (oklab(a), oklab(b));
    ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt()
}

fn hex_to_lch(hex: &str) -> Lch {
    let [l, a, b] = oklab(hex);
    [l, a.hypot(b), b.atan2(a)]
}

/// Nach sRGB; liegt die Farbe außerhalb, sinkt die Buntheit, bis sie passt.
fn lch_to_hex([lightness, chroma, h]: Lch) -> String {
    let mut c = chroma;
    loop {
        let a = c * h.cos();
        let b = c * h.sin();
        let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
        let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
        let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
        let rgb = [
            4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
            -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
            -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
        ];
        if c < 0.002 || rgb.iter().all(|x| (-0.001..=1.001).contains(x)) {
            let byte = |x: f64| (to_gamma(x.clamp(0.0, 1.0)) * 255.0).round() as u8;
            return format!(
                "#{:02x}{:02x}{:02x}",
                byte(rgb[0]),
                byte(rgb[1]),
                byte(rgb[2])
            );
        }
        c *= 0.96;
    }
}

/// `#rrggbb` oder `oklch(L C H)` nach `#rrggbb` in Kleinbuchstaben; `None`, wenn ungültig.
pub fn parse_color(value: &str) -> Option<String> {
    let v = value.trim().to_ascii_lowercase();
    if v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(v);
    }
    let inner = v.strip_prefix("oklch(")?.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split_whitespace().collect();
    let [l, c, h] = parts[..] else { return None };
    let (l, percent) = match l.strip_suffix('%') {
        Some(l) => (l, true),
        None => (l, false),
    };
    let lightness = l.parse::<f64>().ok()? / if percent { 100.0 } else { 1.0 };
    let chroma = c.parse::<f64>().ok()?;
    let hue = h.strip_suffix("deg").unwrap_or(h).parse::<f64>().ok()?;
    let ok = (0.0..=1.0).contains(&lightness)
        && (0.0..=0.4).contains(&chroma)
        && (0.0..=360.0).contains(&hue);
    ok.then(|| lch_to_hex([lightness, chroma, hue.to_radians()]))
}

/// Kontrast nach WCAG, 1 bis 21.
pub fn contrast(a: &str, b: &str) -> f64 {
    let lum = |hex: &str| {
        let [r, g, bl] = linear_rgb(hex);
        0.2126 * r + 0.7152 * g + 0.0722 * bl
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Schwarz oder Weiß, je nachdem, was auf der Fläche besser zu lesen ist.
pub fn readable_text(surface: &str) -> &'static str {
    if contrast(surface, "#000000") >= contrast(surface, "#ffffff") {
        "#000000"
    } else {
        "#ffffff"
    }
}

fn mix(from: &str, to: &str, t: f64) -> String {
    if t >= 1.0 {
        return to.to_owned();
    }
    if t <= 0.0 {
        return from.to_owned();
    }
    let [l1, c1, h1] = hex_to_lch(from);
    let [l2, c2, h2] = hex_to_lch(to);
    let lerp = |x: f64, y: f64| x + (y - x) * t;
    let a = lerp(c1 * h1.cos(), c2 * h2.cos());
    let b = lerp(c1 * h1.sin(), c2 * h2.sin());
    lch_to_hex([lerp(l1, l2), a.hypot(b), b.atan2(a)])
}

/// Alle Töne eines Felds. `calm` (0 bis 100): wie viel ruhiger große Flächen werden.
pub fn field_tones(f: &FieldColors<'_>, calm: f64) -> FieldTones {
    let base = parse_color(f.color).unwrap_or_else(|| "#b4c3d0".to_owned());
    let [l, c, h] = hex_to_lch(&base);
    let tuned = TUNED.iter().find(|(k, _)| *k == base).map(|(_, t)| *t);
    let night_c = (c * 0.9 + 0.03).clamp(0.03, 0.165);

    let day = if tuned.is_some() || l >= 0.62 {
        base.clone()
    } else {
        lch_to_hex([0.62, c, h])
    };
    let day_large = match tuned {
        Some(t) => t[0].to_owned(),
        None => lch_to_hex([0.8 + (l.max(0.62) - 0.6) * 0.25, c * 0.58, h]),
    };
    let own_dark = if f.color_dark == "auto" {
        None
    } else {
        parse_color(f.color_dark)
    };
    let evening = own_dark
        .clone()
        .or_else(|| tuned.map(|t| t[1].to_owned()))
        .unwrap_or_else(|| lch_to_hex([0.45, night_c, h]));
    let [_, dark_c, dark_h] = hex_to_lch(&evening);
    let evening_large = if own_dark.is_some() {
        lch_to_hex([0.29, dark_c * 0.45, dark_h])
    } else {
        tuned.map_or_else(
            || lch_to_hex([0.29, night_c * 0.45, h]),
            |t| t[2].to_owned(),
        )
    };
    let own_text = |value: &str| {
        if value == "auto" {
            None
        } else {
            parse_color(value)
        }
    };
    let calm = calm / 100.0;
    FieldTones {
        day_large: mix(&day, &day_large, calm),
        evening_large: mix(&evening, &evening_large, calm),
        text_day: own_text(f.text).unwrap_or_else(|| readable_text(&day).to_owned()),
        text_evening: own_text(f.text_dark).unwrap_or_else(|| readable_text(&evening).to_owned()),
        day,
        evening,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auto(color: &str) -> FieldColors<'_> {
        FieldColors {
            color,
            color_dark: "auto",
            text: "auto",
            text_dark: "auto",
        }
    }

    /// Beispiel `fields.json` im Vertrag.
    #[test]
    fn matches_contract_example() {
        let t = field_tones(&auto("#62b4ff"), 100.0);
        assert_eq!(t.day, "#62b4ff");
        assert_eq!(t.day_large, "#a1cffb");
        assert_eq!(t.evening, "#055893");
        assert_eq!(t.evening_large, "#092d4b");
        assert_eq!(
            (t.text_day.as_str(), t.text_evening.as_str()),
            ("#000000", "#ffffff")
        );
        let t = field_tones(&auto("#bfd941"), 100.0);
        assert_eq!(t.day_large, "#cadb8e");
        assert_eq!(t.evening, "#505d00");
        assert_eq!(t.evening_large, "#283000");
    }

    #[test]
    fn tuned_start_colors_and_calm() {
        let t = field_tones(&auto("#f7bccb"), 100.0);
        assert_eq!(
            (
                t.day_large.as_str(),
                t.evening.as_str(),
                t.evening_large.as_str()
            ),
            ("#f6c3d0", "#9b3a57", "#431f2b")
        );
        let flat = field_tones(&auto("#f7bccb"), 0.0);
        assert_eq!(
            (flat.day_large.as_str(), flat.evening_large.as_str()),
            ("#f7bccb", "#9b3a57")
        );
    }

    #[test]
    fn parses_colors() {
        assert_eq!(parse_color(" #AABBCC ").as_deref(), Some("#aabbcc"));
        assert!(parse_color("oklch(0.82 0.16 118)").is_some());
        assert!(parse_color("oklch(82% 0.16 118deg)").is_some());
        for bad in [
            "red",
            "#abc",
            "#aabbccdd",
            "oklch(1.2 0.1 10)",
            "oklch(0.5 0.5 10)",
            "oklch(0.5 0.1)",
        ] {
            assert!(parse_color(bad).is_none(), "{bad}");
        }
    }
}
