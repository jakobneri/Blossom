import assert from 'node:assert/strict'
import test from 'node:test'
import * as e from '../../src/neu/felder/engine.ts'
import { fitFanName } from '../../src/neu/felder/faecher.ts'
import { INK_BOTTOM, INK_TOP, type Measure } from '../../src/neu/felder/satz.ts'

const measure: Measure = {
  name: (t) => t.length * 52,
  body: (t) => t.length * 50,
  bearings: () => ({ left: 8, right: 2 }),
}

for (const [label, size] of [['Rechner', { width: 1280, height: 800 }], ['Handy', { width: 390, height: 844 }]] as const) {
  for (const count of [5, 8]) {
    test(`${label}, ${count} Felder: Namen im Fächer liegen im Keil und mit der Tinte am Rand`, () => {
      const compact = e.isCompact(size)
      const scale = e.scaleOf(size)
      const frame = e.openFrame(0, count, size)
      const wedges = e.wedges(frame, size)
      const edge = (compact ? 18 : 28) * scale
      for (let i = 1; i < count; i++) {
        const polygon = wedges[i][0]
        const placed = fitFanName(polygon, 'Netzwerk', { width: size.width, floor: size.height, measure, compact, scale, textScale: scale })
        assert.ok(placed, `Feld ${i}`)
        const { x, y, fs } = placed.name
        const left = x + 0.08 * fs
        const right = x + (8 * 0.52 - 0.02) * fs
        assert.ok(Math.abs(left - edge) < 0.01 || Math.abs(size.width - right - edge) < 0.01)
        const inside = (px: number, py: number) => {
          const sides = polygon.map((a, k) => {
            const b = polygon[(k + 1) % polygon.length]
            return (b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])
          })
          return sides.every((s) => s >= -0.01) || sides.every((s) => s <= 0.01)
        }
        for (const px of [left, right]) for (const py of [y + INK_TOP * fs, y + INK_BOTTOM * fs]) assert.ok(inside(px, py), `Feld ${i}: ${px}, ${py}`)
      }
    })
  }
}
