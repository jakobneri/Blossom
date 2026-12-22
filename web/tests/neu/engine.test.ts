import assert from 'node:assert/strict'
import test from 'node:test'
import type { Curve } from '../../src/neu/api-typen.ts'
import * as e from '../../src/neu/felder/engine.ts'

const TAU = Math.PI * 2
const COUNTS = [1, 3, 5, 7, 8, 9, 12]
const SIZES: Record<string, e.Size> = {
  desktop: { width: 1440, height: 900 },
  ultrawide: { width: 3440, height: 1440 },
  'desktop portrait': { width: 1080, height: 1920 },
  'phone portrait': { width: 390, height: 844 },
  'phone landscape': { width: 844, height: 390 },
  'small phone': { width: 320, height: 568 },
}
const CURVES: Record<string, Curve> = {
  soft: [0.25, 1, 0.5, 1],
  linear: [0, 0, 1, 1],
  swinging: [0.76, 0, 0.24, 1],
  springy: [0.34, 1.56, 0.64, 1],
  'extreme overshoot': [0.2, 2, 0.2, 2],
  'extreme undershoot': [0.8, -1, 0.8, -1],
  'both ways': [0.5, -1, 0.5, 2],
}
const sum = (l: number[]) => l.reduce((a, b) => a + b, 0)
const near = (a: number, b: number, tolerance: number, message: string) =>
  assert.ok(Math.abs(a - b) <= tolerance, `${message}: ${a} statt ${b}`)

/** Sehr ungleiche Gewichte: jedes dritte Feld groß, jedes vierte winzig. */
const fields = (n: number): e.Weighted[] =>
  Array.from({ length: n }, (_, i) => ({
    weight_day: i % 3 === 0 ? 5 : i % 4 === 1 ? 0.1 : 1,
    weight_evening: 1 + (i % 2),
    usage: 0.5 + (i % 3) * 0.5,
  }))

function eachCase(run: (n: number, size: e.Size, label: string) => void) {
  for (const n of COUNTS) for (const [name, size] of Object.entries(SIZES)) run(n, size, `${n} fields, ${name}`)
}

/** Gilt für jedes Bild, auch mitten in der Bewegung. */
function checkFrame(frame: e.Frame, size: e.Size, label: string) {
  const { bounds, dot, radius } = frame
  assert.ok([...bounds, ...dot, radius].every(Number.isFinite), `${label}: finite`)
  for (let i = 1; i < bounds.length; i++) assert.ok(bounds[i] >= bounds[i - 1] - 1e-9, `${label}: field ${i - 1} below zero`)
  near(bounds[bounds.length - 1] - bounds[0], TAU, 1e-6, `${label}: full turn`)
  for (const [v, max] of [[dot[0], size.width], [dot[1], size.height]]) {
    assert.ok(v >= radius - 1e-6 && v <= max - radius + 1e-6, `${label}: dot leaves window`)
  }
  near(sum(e.areaShares(frame, size)), 1, 2e-3, `${label}: fields cover the window`)
  for (const [x, y] of e.wedges(frame, size).flat(2)) {
    assert.ok(x >= -1e-6 && y >= -1e-6 && x <= size.width + 1e-6 && y <= size.height + 1e-6, `${label}: corner outside`)
  }
}

test('shares add up and respect the minimum', () => {
  for (const n of COUNTS)
    for (const compact of [true, false])
      for (const evening of [true, false]) {
        const s = e.shares(fields(n), evening, compact)
        near(sum(s), 1, 1e-9, `${n} sum`)
        const wanted = compact ? 0.085 : 0.05
        const min = n * wanted > 1 ? 0.75 / n : wanted
        assert.ok(Math.min(...s) >= min - 1e-9, `${n} fields, compact ${compact}: ${Math.min(...s)}`)
      }
  assert.deepEqual(e.shares(fields(3).map((f) => ({ ...f, usage: 0 })), false, false), [1 / 3, 1 / 3, 1 / 3])
})

test('start: areas match the shares, for every count and format', () => {
  eachCase((n, size, label) => {
    for (const side of ['right', 'left'] as const) {
      const parts = e.shares(fields(n), false, e.isCompact(size))
      const frame = e.startFrame(parts, size, side)
      checkFrame(frame, size, `${label}, ${side}`)
      e.areaShares(frame, size).forEach((a, i) => near(a, parts[i], 4e-3, `${label}, ${side}, field ${i}`))
    }
  })
})

test('open: the open field is by far the largest, the others stay reachable', () => {
  eachCase((n, size, label) => {
    for (let k = 0; k < n; k++) {
      const frame = e.openFrame(k, n, size)
      checkFrame(frame, size, `${label}, open ${k}`)
      const a = e.areaShares(frame, size)
      assert.ok(a[k] > 0.5, `${label}, open ${k}: ${a[k]}`)
      a.forEach((v) => assert.ok(v > 0.003, `${label}, open ${k}: field vanished`))
      assert.equal(e.fieldAt(frame, [size.width / 2, 5]), k)
    }
  })
})

test('fieldAt finds the wedge that contains the point', () => {
  eachCase((n, size, label) => {
    const frame = e.startFrame(e.shares(fields(n), true, e.isCompact(size)), size, 'right')
    e.wedges(frame, size).forEach((parts, i) => {
      for (const p of parts) {
        const center: e.Point = [sum(p.map((q) => q[0])) / p.length, sum(p.map((q) => q[1])) / p.length]
        assert.equal(e.fieldAt(frame, center), i, `${label}, field ${i}`)
      }
    })
  })
})

test('every curve keeps fields and dot valid on the way, also when it overshoots', () => {
  eachCase((n, size, label) => {
    const start = e.startFrame(e.shares(fields(n), false, e.isCompact(size)), size, 'left')
    for (const open of new Set([0, n >> 1, n - 1])) {
      const target = e.nearest(start, e.openFrame(open, n, size))
      for (const [name, curve] of Object.entries(CURVES))
        for (let i = 0; i <= 20; i++) {
          const frame = e.interpolate(start, target, e.ease(curve, i / 20), size)
          checkFrame(frame, size, `${label}, ${name} at ${i * 5} %`)
        }
    }
  })
})

test('movement starts and ends exactly', () => {
  const size = SIZES.desktop
  const from = e.startFrame([0.5, 0.5], size, 'right')
  const to = e.openFrame(1, 2, size)
  assert.equal(e.interpolate(from, to, 0, size), from)
  assert.equal(e.interpolate(from, to, 1, size), to)
})

test('nearest never turns further than half a round', () => {
  const size = SIZES.desktop
  const from = e.startFrame([0.4, 0.3, 0.3], size, 'right')
  const turned = { ...from, bounds: from.bounds.map((b) => b + 3 * TAU) }
  e.nearest(from, turned).bounds.forEach((b, i) => near(b, from.bounds[i], 1e-9, 'bound'))
})

test('dragging keeps the dot inside the window, even in a tiny one', () => {
  for (const size of [...Object.values(SIZES), { width: 60, height: 60 }]) {
    const frame = e.startFrame([0.6, 0.4], size, 'right')
    for (const target of [[-500, -500], [9999, 9999], [size.width / 2, -1]] as e.Point[]) {
      const { dot } = e.dragFrame(frame, target, size)
      assert.ok(dot[0] > 0 && dot[0] < size.width && dot[1] > 0 && dot[1] < size.height)
    }
  }
})

test('grown field gains, all others give', () => {
  const g = e.grown([0.5, 0.3, 0.2], 1, 16)
  near(sum(g), 1, 1e-9, 'sum')
  assert.ok(g[1] > 0.3 && g[0] < 0.5 && g[2] < 0.2)
})

test('easing matches CSS cubic-bezier', () => {
  near(e.ease(CURVES.linear, 0.3), 0.3, 1e-6, 'linear')
  // Vergleichswerte aus der Definition von `ease` in CSS.
  near(e.ease([0.25, 0.1, 0.25, 1], 0.5), 0.8024, 1e-3, 'ease')
  assert.deepEqual([e.ease(CURVES.springy, 0), e.ease(CURVES.springy, 1)], [0, 1])
  assert.ok(Math.max(...Array.from({ length: 50 }, (_, i) => e.ease(CURVES.springy, i / 50))) > 1.05)
})

test('text waits until the fields are 93 % there and stay there', () => {
  near(e.settledAt(CURVES.linear), 0.93, 0.01, 'linear')
  assert.ok(e.settledAt(CURVES.soft) < 0.6)
  for (const curve of Object.values(CURVES)) {
    const from = e.settledAt(curve)
    for (let t = from; t <= 1; t += 0.01) near(e.ease(curve, t), 1, 0.071, `settled ${curve}`)
  }
})

test('page without a field: all fields share the fan, the rest stays free', () => {
  for (const size of [{ width: 1280, height: 800 }, { width: 390, height: 844 }])
    for (const count of [1, 5, 8, 12]) {
      const frame = e.pageFrame(count, size)
      assert.equal(frame.bounds.length, count + 1)
      const used = e.areaShares(frame, size)
      assert.ok(used.every((s) => s > 0))
      assert.ok(used.reduce((a, b) => a + b, 0) < 0.5, `${count} fields`)
    }
})
