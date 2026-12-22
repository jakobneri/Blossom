// Offenes Feld: sein Name als Überschrift, die anderen als schmale Keile in einem Fächer.
// Dort steht jeder Name am Fensterrand und ist so groß, wie der Keil an seiner Stelle hoch ist.
import type { Polygon } from './engine.ts'
import { INK_BOTTOM, INK_TOP, type Measure } from './satz.ts'

/** Senkrechte Strecke eines konvexen Vielecks bei `x`; `null` daneben. */
function heightAt(polygon: Polygon, x: number): [number, number] | null {
  let top = Infinity
  let bottom = -Infinity
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length]
    if (x < Math.min(a[0], b[0]) - 0.01 || x > Math.max(a[0], b[0]) + 0.01) return
    const t = Math.abs(b[0] - a[0]) < 0.01 ? [0, 1] : [(x - a[0]) / (b[0] - a[0])]
    for (const at of t) {
      const y = a[1] + (b[1] - a[1]) * at
      top = Math.min(top, y)
      bottom = Math.max(bottom, y)
    }
  })
  return top < bottom ? [top, bottom] : null
}

export interface FanOptions {
  width: number
  /** Darunter steht nichts: unterer Fensterrand oder Oberkante der Leiste. */
  floor: number
  measure: Measure
  compact: boolean
  scale: number
  textScale: number
}

export function fitFanName(polygon: Polygon, name: string, { width, floor, measure, compact, scale, textScale }: FanOptions): { name: { x: number; y: number; fs: number } } | null {
  const side = measure.bearings?.(name) ?? { left: 0, right: 0 }
  const ink = (measure.name(name) - side.left - side.right) / 100
  const cap = INK_BOTTOM - INK_TOP
  const edge = (compact ? 18 : 28) * scale
  const right = polygon.reduce((sum, p) => sum + p[0], 0) / polygon.length > width / 2
  const outer = right ? width - edge : edge
  for (let fs = (compact ? 18.5 : 27) * textScale; fs > 7; fs *= 0.95) {
    const inner = right ? outer - ink * fs : outer + ink * fs
    const a = heightAt(polygon, outer)
    const b = heightAt(polygon, inner)
    if (!a || !b) continue
    const top = Math.max(a[0], b[0])
    const bottom = Math.min(a[1], b[1], floor - 6 * scale)
    // Unter 11 px Schrift zählt nur noch, dass der Name überhaupt Platz hat.
    if (bottom - top < fs * cap * (fs > 11 * scale ? 1.35 : 1)) continue
    const middle = (top + bottom) / 2
    return { name: { x: Math.min(outer, inner) - (side.left / 100) * fs, y: middle - ((INK_TOP + INK_BOTTOM) / 2) * fs, fs } }
  }
  return null
}

/** Überschrift einer Seite: höchstens `cap` groß, die Tinte passt in `max` und beginnt an der Textkante. */
export function pageHeading(name: string, topic: boolean, width: number, { compact, scale, textScale, measure }: Omit<FanOptions, 'width' | 'floor'>): { name: { x: number; y: number; fs: number } } {
  const side = measure.bearings?.(name) ?? { left: 0, right: 0 }
  const ink = (measure.name(name) - side.left - side.right) / 100
  const max = compact ? width - 36 * scale : Math.min(width * 0.59, 940 * scale)
  const cap = (compact ? (topic ? 76 : 104) : topic ? 150 : 212) * scale
  const fs = Math.max(24, Math.min(cap, ink > 0 ? max / ink : cap))
  // Ränder von `.seitenkopf` in seiten.css.
  const [left, top] = compact ? [18, 26] : [64, 40]
  return { name: { x: left * textScale - (side.left / 100) * fs, y: top * textScale, fs } }
}
