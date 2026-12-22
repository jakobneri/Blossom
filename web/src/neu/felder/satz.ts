// Schriftmaße und der Satz eines Namens ohne Text (Vorschau in den Einstellungen). Reine Funktionen ohne DOM.
// Namen mit Text setzt fluss.ts.
import type { Point, Polygon, Size } from './engine.ts'

export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

/** Leerraum neben der Tinte des ersten und letzten Buchstabens bei 100 px, samt Laufweite. */
export interface Bearings {
  left: number
  right: number
}

/** Schriftbreiten bei 100 px Schriftgröße; die Breite wächst linear mit der Größe. */
export interface Measure {
  /** Fehlt das, gilt der Kasten des Worts als Tinte. */
  bearings?: (text: string) => Bearings
  name(text: string): number
  body(text: string, bold: boolean): number
  code?(text: string): number
}

export interface Margins {
  /** Abstand zum Fensterrand. */
  edge: number
  /** Abstand zum Nachbarfeld. */
  neighbour: number
}

export interface Keepout {
  center: Point
  radius: number
  /** Zusätzlich frei zu halten, z. B. die Leiste der Suche (mit Abstand). */
  rect?: Rect
}

export interface Placed {
  name: { x: number; y: number; fs: number }
}

export interface FitOptions {
  size: Size
  margins: Margins
  keepout: Keepout
  measure: Measure
  compact: boolean
  /** Maßstab aus `scaleOf`. */
  scale: number
  /** Größte Größe des Namens. */
  fsMax?: number
}

/** Tinte der Großbuchstaben liegt bei Heros zwischen 0,18 und 0,91 der Zeile (Zeilenhöhe 1), Unterlängen reichen 0,22 tiefer. */
export const INK_TOP = 0.18
export const INK_BOTTOM = 0.91
export const DESCENDER = 0.22
/** Hier zeichnet die Vorschau der Einstellungen die Grundlinie. */
const PREVIEW_BASELINE = 0.85

const lerp = (a: number, b: number, t: number) => a + (b - a) * t

export const hasDescender = (name: string) => /[gjpqyçß,;]/.test(name)

// ---------- Geometrie ----------

interface Wall {
  a: Point
  b: Point
  length: number
  margin: number
}

/** Kanten des Vielecks mit ihrem Mindestabstand: am Fensterrand `edge`, sonst `neighbour`. */
export function walls(polygon: Polygon, size: Size, margins: Margins): Wall[] {
  const on = (a: Point, b: Point, axis: 0 | 1, value: number) =>
    Math.abs(a[axis] - value) < 0.5 && Math.abs(b[axis] - value) < 0.5
  return polygon.map((a, i) => {
    const b = polygon[(i + 1) % polygon.length]
    const window = on(a, b, 0, 0) || on(a, b, 0, size.width) || on(a, b, 1, 0) || on(a, b, 1, size.height)
    return { a, b, length: Math.hypot(b[0] - a[0], b[1] - a[1]), margin: window ? margins.edge : margins.neighbour }
  })
}

function orientation(polygon: Polygon): number {
  let twice = 0
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length]
    twice += a[0] * b[1] - b[0] * a[1]
  })
  return twice >= 0 ? 1 : -1
}

/** Liegt das Rechteck im Vieleck mit Rand und außerhalb der Sperrzone? Das Vieleck ist konvex. */
export function rectFits(rect: Rect, walls: Wall[], sign: number, keepout: Keepout): boolean {
  const corners: Point[] = [
    [rect.x, rect.y],
    [rect.x + rect.w, rect.y],
    [rect.x + rect.w, rect.y + rect.h],
    [rect.x, rect.y + rect.h],
  ]
  for (const wall of walls) {
    if (wall.length < 1e-6) continue
    const dx = wall.b[0] - wall.a[0]
    const dy = wall.b[1] - wall.a[1]
    for (const p of corners) {
      // Im Uhrzeigersinn auf dem Bildschirm (y nach unten) liegt das Innere rechts der Kante.
      const distance = (sign * (dx * (p[1] - wall.a[1]) - dy * (p[0] - wall.a[0]))) / wall.length
      if (distance < wall.margin) return false
    }
  }
  if (keepout.rect) {
    const k = keepout.rect
    if (rect.x < k.x + k.w && rect.x + rect.w > k.x && rect.y < k.y + k.h && rect.y + rect.h > k.y) return false
  }
  const nx = Math.min(Math.max(keepout.center[0], rect.x), rect.x + rect.w)
  const ny = Math.min(Math.max(keepout.center[1], rect.y), rect.y + rect.h)
  return Math.hypot(nx - keepout.center[0], ny - keepout.center[1]) >= keepout.radius
}

// ---------- Name ----------

/** Größter Name in einem Keil, möglichst weit oben links; `null`, wenn er auch in 9 px nicht passt. */
export function fitName(polygon: Polygon, name: string, o: FitOptions): Placed | null {
  if (polygon.length < 3) return null
  const sign = orientation(polygon)
  const wall = walls(polygon, o.size, o.margins)
  const xs = polygon.map((p) => p[0])
  const ys = polygon.map((p) => p[1])
  const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
  const wide = o.measure.name(name) / 100
  const high = INK_BOTTOM - INK_TOP + (hasDescender(name) ? DESCENDER : 0)

  const place = (fs: number): Placed | null => {
    const w = wide * fs
    const h = high * fs
    if (w > right - left || h > bottom - top) return null
    for (let r = 0; r <= 18; r++) {
      const y = lerp(top, bottom - h, r / 18)
      for (let c = 0; c <= 7; c++) {
        const x = lerp(left, right - w, c / 7)
        if (rectFits({ x, y, w, h }, wall, sign, o.keepout)) return { name: { x, y: y + (INK_BOTTOM - INK_TOP - PREVIEW_BASELINE) * fs, fs } }
      }
    }
    return null
  }

  let low = 9
  let max = o.fsMax ?? 40 * o.scale
  let best = place(low)
  if (!best) return null
  for (let i = 0; i < 12; i++) {
    const middle = (low + max) / 2
    const found = place(middle)
    if (found) {
      best = found
      low = middle
    } else max = middle
  }
  return best
}
