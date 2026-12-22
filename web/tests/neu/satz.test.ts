import assert from 'node:assert/strict'
import test from 'node:test'
import * as e from '../../src/neu/felder/engine.ts'
import { fitStart } from '../../src/neu/felder/anfang.ts'
import { flow } from '../../src/neu/felder/fluss.ts'
import { fitName, INK_BOTTOM, INK_TOP, rectFits, walls, type FitOptions, type Measure } from '../../src/neu/felder/satz.ts'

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

const topics = ['Eins', 'Zwei', 'Drei', 'Vier'].map((name, i) => ({ id: `t${i + 1}`, name }))
const largest = (frame: e.Frame, size: e.Size) => e.wedges(frame, size).flat().reduce((a, b) => (e.area(b) > e.area(a) ? b : a))
const start = (o: FitOptions, frame: e.Frame) => ({ size: o.size, measure, compact: o.compact, scale: o.scale, textScale: o.scale, obstacles: [{ x: frame.dot[0], y: frame.dot[1], r: frame.radius + 18 * o.scale }] })

for (const [label, size] of Object.entries(SIZES)) {
  for (const count of [1, 5, 8, 12]) {
    test(`${label}, ${count} Felder: Namen und Zeilen bleiben im Feld und abseits vom Punkt`, () => {
      const { frame, options } = setup(size, count)
      const polygons = e.wedges(frame, size)
      for (let i = 0; i < count; i++) {
        const biggest = polygons[i].reduce((a, b) => (e.area(b) > e.area(a) ? b : a))
        const placed = fitStart(biggest, { name: NAMES[i % 8], fresh: i % 2, freshText: (n) => `${n} neu`, newest: [], topics }, start(options, frame))
        assert.ok(placed, `Feld ${i} ohne Platz`)
        assert.ok(placed.name.fs > 0)
        const w = (measure.name(NAMES[i % 8]) / 100) * placed.name.fs
        for (const row of placed.rows) {
          assert.ok(row.x >= 0 && row.y >= 0 && row.x <= size.width && row.y < size.height)
          assert.ok(row.words.length > 0)
        }
        assert.ok(placed.name.x >= -0.5 && placed.name.x + w <= size.width + 0.5)
        assert.ok(placed.name.y + INK_TOP * placed.name.fs >= 0 && placed.name.y + INK_BOTTOM * placed.name.fs <= size.height)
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
  const a = fitName(e.wedges(small.frame, SIZES.small)[0][0], 'Reisen', { ...small.options, fsMax: 400 })
  const b = fitName(e.wedges(big.frame, SIZES.desktop)[0][0], 'Reisen', { ...big.options, fsMax: 400 })
  assert.ok(a && b && b.name.fs > a.name.fs)
})

test('Themen werden gekürzt statt abgeschnitten, ohne Komma am Ende', () => {
  const { frame, options } = setup(SIZES.desktop, 5)
  const polygon = largest(frame, SIZES.desktop)
  const many = Array.from({ length: 90 }, (_, i) => ({ id: `t${i}`, name: `Ein langes Thema ${i}` }))
  const placed = fitStart(polygon, { name: 'Reisen', fresh: 0, freshText: () => '', newest: [], topics: many }, start(options, frame))
  assert.ok(placed)
  const last = placed.rows.at(-1)
  assert.ok(last?.cut && last.p.quiet)
})

test('Neues steht vor den Themen und öffnet seinen Eintrag', () => {
  const { frame, options } = setup(SIZES.desktop, 5)
  const ref = { kind: 'note' as const, id: 'n1' }
  const placed = fitStart(largest(frame, SIZES.desktop), { name: 'Reisen', fresh: 1, freshText: (n) => `${n} neu`, newest: [{ title: 'Packliste', ref }], topics }, start(options, frame))
  assert.ok(placed)
  assert.ok(placed.rows[0].p.fresh)
  assert.deepEqual(placed.rows[0].p.act, { open: ref })
  assert.deepEqual(placed.rows[1].words[0].act, { topic: 't1' })
})

test('nummerierter Schritt: links rückt die Folgezeile ein, rechts bleibt die Kante', () => {
  const words = 'Neue Images laden und danach die Container neu erstellen lassen'.split(' ').map((t) => ({ t }))
  const paragraph = { words, fs: 20, lh: 28, indent: 40, number: 1 }
  // Ein breiter Streifen: nichts begrenzt die Zeile außer `maxWidth`.
  const edges: [number, number, number][] = [[1, 0, 1000], [-1, 0, 1000], [0, 1, 1000], [0, -1, 1000]]
  const set = (right: boolean) => flow(edges, { measure, obstacles: [], maxWidth: 260 }, 500, 100, [paragraph], right)
  const left = set(false)!.rows
  assert.ok(left.length > 1)
  assert.equal(left[0].x, 500)
  assert.ok(left.slice(1).every((r) => r.x === 540))
  const right = set(true)!.rows
  assert.ok(right.length > 1)
  assert.ok(right.every((r) => r.x === 500))
})
