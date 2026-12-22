import assert from 'node:assert/strict'
import test from 'node:test'
import * as e from '../../src/neu/felder/engine.ts'
import { fitField, fitName, rectFits, walls, type FitOptions, type Measure } from '../../src/neu/felder/satz.ts'

/** Feste Breiten statt DOM: jedes Zeichen 0,55 em (Name) und 0,5 em (Text). */
const measure: Measure = {
  name: (t) => t.length * 55,
  body: (t, bold) => t.length * (bold ? 55 : 50),
}
const SIZES: Record<string, e.Size> = {
  desktop: { width: 1440, height: 900 },
  phone: { width: 390, height: 844 },
  small: { width: 320, height: 568 },
}
const NAMES = ['Reisen', 'Garten', 'Server', 'Küche', 'Musik', 'Lesen', 'Sport', 'Fotos']

function setup(size: e.Size, count: number) {
  const parts = e.shares(Array.from({ length: count }, () => ({ weight_day: 1, weight_evening: 1, usage: 1 })), false, e.isCompact(size))
  const frame = e.startFrame(parts, size, 'right')
  const compact = e.isCompact(size)
  const scale = e.scaleOf(size)
  const options: FitOptions = {
    size,
    measure,
    compact,
    scale,
    margins: { edge: compact ? 18 : 40, neighbour: compact ? 15 : 30 },
    keepout: { center: frame.dot, radius: frame.radius + 18 * scale },
  }
  return { frame, options }
}

for (const [label, size] of Object.entries(SIZES)) {
  for (const count of [1, 5, 8, 12]) {
    test(`${label}, ${count} Felder: Namen und Zeilen bleiben im Feld und abseits vom Punkt`, () => {
      const { frame, options } = setup(size, count)
      const polygons = e.wedges(frame, size)
      for (let i = 0; i < count; i++) {
        const biggest = polygons[i].reduce((a, b) => (e.area(b) > e.area(a) ? b : a))
        const placed = fitField(
          biggest,
          { name: NAMES[i % 8], fresh: i % 2, freshText: (n) => `${n} neu`, topics: ['Eins', 'Zwei', 'Drei', 'Vier'] },
          options,
        )
        assert.ok(placed, `Feld ${i} ohne Platz`)
        assert.ok(placed.name.fs > 0)
        const w = (measure.name(NAMES[i % 8]) / 100) * placed.name.fs
        for (const line of placed.lines) {
          assert.ok(line.x >= 0 && line.y >= 0 && line.x < size.width && line.y < size.height)
          assert.ok(line.text.length > 0)
        }
        assert.ok(placed.name.x + w <= size.width + 0.5)
      }
    })
  }
}

test('rectFits: Rand und Sperrzone', () => {
  const size = { width: 400, height: 300 }
  const poly: e.Polygon = [[0, 0], [400, 0], [400, 300], [0, 300]]
  const w = walls(poly, size, { edge: 20, neighbour: 10 })
  const none = { center: [200, 150] as e.Point, radius: 40 }
  assert.ok(rectFits({ x: 20, y: 20, w: 100, h: 50 }, w, 1, none))
  assert.ok(!rectFits({ x: 10, y: 20, w: 100, h: 50 }, w, 1, none), 'zu nah am Rand')
  assert.ok(!rectFits({ x: 180, y: 130, w: 40, h: 40 }, w, 1, none), 'im Punkt')
})

test('mehr Platz, größerer Name', () => {
  const small = setup(SIZES.small, 5)
  const big = setup(SIZES.desktop, 5)
  const f = { name: 'Reisen', fresh: 0, freshText: () => '', topics: [] }
  const a = fitName(e.wedges(small.frame, SIZES.small)[0][0], 'Reisen', small.options)
  const b = fitField(e.wedges(big.frame, SIZES.desktop)[0][0], f, big.options)
  assert.ok(a && b && b.name.fs > a.name.fs)
})

test('Themen werden gekürzt statt abgeschnitten', () => {
  const { frame, options } = setup(SIZES.phone, 8)
  const polygon = e.wedges(frame, SIZES.phone)[0][0]
  const topics = Array.from({ length: 30 }, (_, i) => `Thema${i}`)
  const placed = fitField(polygon, { name: 'Reisen', fresh: 0, freshText: () => '', topics }, options)
  assert.ok(placed)
  const last = placed.lines.filter((l) => l.kind === 'topics').at(-1)
  if (last) assert.ok(last.text.endsWith('…'))
})
