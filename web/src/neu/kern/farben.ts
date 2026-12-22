// Farbtöne eines Felds. Verbindlich rechnet der Server (`tones` in GET /fields);
// der Client nutzt das nur für die Vorschau in den Einstellungen und für Mock-Daten.
import type { FieldConfig, FieldTones } from '../api-typen.ts'

/** OKLCH: Helligkeit 0 bis 1, Buntheit, Farbton im Bogenmaß. */
type Lch = [number, number, number]

/** Von Hand abgestimmte Töne der Startfelder: Tag groß, Abend, Abend groß. */
const TUNED: Record<string, [string, string, string]> = {
  '#b4c3d0': ['#bccad5', '#33485a', '#1f2d39'],
  '#ff5a36': ['#ffab90', '#a32d12', '#451c12'],
  '#1fa97c': ['#8ed2b0', '#0b6549', '#0e382b'],
  '#b79fff': ['#c9b9fc', '#5a3fb4', '#2c2252'],
  '#f7bccb': ['#f6c3d0', '#9b3a57', '#431f2b'],
}

const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v))
const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
const toGamma = (c: number) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055)

function linearRgb(hex: string): [number, number, number] {
  const n = parseInt(hex.slice(1), 16)
  return [toLinear((n >> 16) / 255), toLinear(((n >> 8) & 255) / 255), toLinear((n & 255) / 255)]
}

function hexToLch(hex: string): Lch {
  const [r, g, b] = linearRgb(hex)
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s
  const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, Math.hypot(a, bb), Math.atan2(bb, a)]
}

/** Nach sRGB; liegt die Farbe außerhalb, sinkt die Buntheit, bis sie passt. */
function lchToHex([L, chroma, h]: Lch): string {
  for (let C = chroma; ; C *= 0.96) {
    const a = C * Math.cos(h)
    const b = C * Math.sin(h)
    const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
    const rgb = [
      4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
      -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
      -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ]
    if (C < 0.002 || rgb.every((x) => x >= -0.001 && x <= 1.001)) {
      return `#${rgb.map((x) => Math.round(toGamma(clamp(x, 0, 1)) * 255).toString(16).padStart(2, '0')).join('')}`
    }
  }
}

/** `#rrggbb` oder `oklch(L C H)` nach `#rrggbb`; `null`, wenn ungültig. */
export function parseColor(value: string): string | null {
  const v = value.trim().toLowerCase()
  if (/^#[0-9a-f]{6}$/.test(v)) return v
  const m = /^oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+)(?:deg)?\s*\)$/.exec(v)
  if (!m) return null
  const L = Number(m[1]) / (m[2] ? 100 : 1)
  const C = Number(m[3])
  const H = Number(m[4])
  if (!(L <= 1 && C <= 0.4 && H <= 360)) return null
  return lchToHex([L, C, (H * Math.PI) / 180])
}

/** Kontrast nach WCAG, 1 bis 21. */
export function contrast(a: string, b: string): number {
  const lum = (hex: string) => {
    const [r, g, bl] = linearRgb(hex)
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl
  }
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

/** Schwarz oder Weiß, je nachdem, was auf der Fläche besser zu lesen ist. */
export function readableText(surface: string): string {
  return contrast(surface, '#000000') >= contrast(surface, '#ffffff') ? '#000000' : '#ffffff'
}

function mix(from: string, to: string, t: number): string {
  if (t >= 1) return to
  if (t <= 0) return from
  const [L1, C1, h1] = hexToLch(from)
  const [L2, C2, h2] = hexToLch(to)
  const lerp = (x: number, y: number) => x + (y - x) * t
  const a = lerp(C1 * Math.cos(h1), C2 * Math.cos(h2))
  const b = lerp(C1 * Math.sin(h1), C2 * Math.sin(h2))
  return lchToHex([lerp(L1, L2), Math.hypot(a, b), Math.atan2(b, a)])
}

type Colors = Pick<FieldConfig, 'color' | 'color_dark' | 'text' | 'text_dark'>

/** Alle Töne eines Felds. `calm` (0 bis 100): wie viel ruhiger große Flächen werden. */
export function fieldTones(field: Colors, calm = 100): FieldTones {
  const base = parseColor(field.color) ?? '#b4c3d0'
  const [L, C, h] = hexToLch(base)
  const tuned = TUNED[base]
  const nightC = clamp(C * 0.9 + 0.03, 0.03, 0.165)

  const day = tuned || L >= 0.62 ? base : lchToHex([0.62, C, h])
  const dayLarge = tuned?.[0] ?? lchToHex([0.8 + (Math.max(L, 0.62) - 0.6) * 0.25, C * 0.58, h])

  const ownDark = field.color_dark === 'auto' ? null : parseColor(field.color_dark)
  const evening = ownDark ?? tuned?.[1] ?? lchToHex([0.45, nightC, h])
  const [, darkC, darkH] = hexToLch(evening)
  const eveningLarge = ownDark
    ? lchToHex([0.29, darkC * 0.45, darkH])
    : (tuned?.[2] ?? lchToHex([0.29, nightC * 0.45, h]))

  return {
    day,
    day_large: mix(day, dayLarge, calm / 100),
    evening,
    evening_large: mix(evening, eveningLarge, calm / 100),
    text_day: (field.text === 'auto' ? null : parseColor(field.text)) ?? readableText(day),
    text_evening: (field.text_dark === 'auto' ? null : parseColor(field.text_dark)) ?? readableText(evening),
  }
}
