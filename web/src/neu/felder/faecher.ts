// Namen im Fächer: neben oder unter einem großen Feld liegen die anderen als schmale Keile.
// Jeder Name steht am Fensterrand und ist so groß, wie der Keil an seiner Stelle hoch ist.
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
