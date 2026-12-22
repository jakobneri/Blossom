import assert from 'node:assert/strict'
import test from 'node:test'
import type { Field, Suggestion } from '../../src/neu/api-typen.ts'
import * as e from '../../src/neu/felder/engine.ts'
import { fitBlock, flowMargins, freeSpan } from '../../src/neu/felder/fluss.ts'
import type { Measure } from '../../src/neu/felder/satz.ts'
import { barSize, searchLayout } from '../../src/neu/felder/suche.ts'
import { draftTargets, fitTargets, isNote, mustAsk, pickTargets, splitNote, type Pick } from '../../src/neu/felder/ziele.ts'

const measure: Measure = { name: (t) => t.length * 55, body: (t, bold) => t.length * (bold ? 55 : 50) }
const topic = (field: string, id: string, name: string) => ({ id, name, field, entries: 1, new_entries: 0, updated_at: 0, version: 1 })
const field = (id: string, name: string, topics: [string, string][]): Field =>
  ({ id, name, topics: topics.map(([t, n]) => topic(id, t, n)) }) as unknown as Field
const fields = [
  field('garten', 'Garten', [['t1', 'Beete'], ['t2', 'Kompost']]),
  field('reisen', 'Reisen', [['t3', 'Italien'], ['t4', 'Bahn']]),
  field('leer', 'Leer', []),
]
const hint = (over: Partial<Suggestion> = {}): Suggestion => ({ field: 'reisen', topic: { id: 't4', name: 'Bahn' }, confidence: 0.6, reason: 'embedding', ...over })
const texts = { here: 'hierher', fresh: (n: string) => `${n}, neu` }
const pick: Pick = { title: 'Plane', draft: null, items: [], here: [{ field: 'garten', topic: 't2' }], field: 'garten' }

test('kurze Wörter suchen, Sätze werden gespeichert', () => {
  for (const q of ['zelt', 'zwei wörter', 'v1.2', 'ein paar kurze worte']) assert.equal(isNote(q), false, q)
  for (const q of ['Titel: Rest', 'Plane kaufen.', 'erste Zeile\nzweite', 'das sind jetzt mehr als vier', 'x'.repeat(31)]) assert.equal(isNote(q), true, q)
})

test('Titel und Text trennen', () => {
  assert.deepEqual(splitNote(' Plane: vier Meter '), { title: 'Plane', text: 'vier Meter' })
  assert.deepEqual(splitNote('Erste Zeile\nRest'), { title: 'Erste Zeile', text: 'Rest' })
  assert.deepEqual(splitNote('Ohne Trenner'), { text: 'Ohne Trenner' })
  assert.deepEqual(splitNote('Version 1.2 testen'), { text: 'Version 1.2 testen' })
  assert.deepEqual(splitNote('z. B. eine Plane'), { text: 'z. B. eine Plane' })
  assert.deepEqual(splitNote('Nur ein Satz.'), { text: 'Nur ein Satz.' })
})

test('wann nach dem Ziel gefragt wird', () => {
  assert.equal(mustAsk('auto', null), true)
  assert.equal(mustAsk('auto', hint()), false)
  assert.equal(mustAsk('unsure', hint()), true)
  assert.equal(mustAsk('unsure', hint({ confidence: 0.9 })), false)
  assert.equal(mustAsk('unsure', hint({ reason: 'topic' })), false)
  assert.equal(mustAsk('ask', hint({ reason: 'topic' })), true)
  assert.equal(mustAsk('ask', hint({ reason: 'rule' })), false)
})

test('Entwurf: Vorschlag markiert, sein Feld am größten', () => {
  const view = draftTargets(fields, { suggestion: hint(), alternatives: [hint({ field: 'garten', topic: { id: 't1', name: 'Beete' }, confidence: 0.2 })] }, [1, 1, 1], texts)
  assert.equal(view.lead, 1)
  assert.deepEqual(view.aim?.target, { topic: 't4' })
  assert.equal(view.words[1].find((w) => w.look === 'aim')?.t, 'Bahn')
  assert.ok(view.weights[1] > view.weights[0] && view.weights[0] > view.weights[2])
  assert.deepEqual(view.words[2][0].act, { target: { field: 'leer' }, label: 'Leer' })
  assert.equal(draftTargets(fields, null, [3, 2, 1], texts).aim, null)
})

test('Zielwahl: filtern, jetziger Ort blass, unbekannter Name legt ein Thema an', () => {
  const open = pickTargets(fields, pick, '', 0, null, false, texts)
  assert.equal(open.aim, null)
  assert.equal(open.words[0][1].look, 'here')
  const typed = pickTargets(fields, pick, 'ba', 0, null, false, texts)
  assert.deepEqual([typed.lead, typed.aim?.target], [1, { topic: 't4' }])
  assert.equal(typed.words[0].length, 0)
  const fresh = pickTargets(fields, pick, 'Zelte', 1, null, false, texts)
  assert.deepEqual(fresh.aim, { target: { field: 'reisen', new_topic: 'Zelte' }, field: 1, label: 'Reisen', fresh: true })
  assert.ok(fresh.words.every((w) => w.length === 1 && w[0].t === 'Zelte, neu'))
})

test('freie Strecke: Hindernis lässt die breitere Seite', () => {
  const edges: Parameters<typeof freeSpan>[0] = [[1, 0, -10], [-1, 0, 400]]
  assert.deepEqual(freeSpan(edges, 0, 10, []), [10, 400])
  assert.deepEqual(freeSpan(edges, 0, 10, [{ x: 100, y: 0, w: 50, h: 50 }]), [150, 400])
  assert.deepEqual(freeSpan(edges, 60, 70, [{ x: 100, y: 0, w: 50, h: 50 }]), [10, 400])
})

test('Leiste wächst mit dem Text und bleibt im Fenster', () => {
  const desk = { width: 1280, height: 800 }
  const one = barSize({ value: 'zelt', buttons: ['Speichern'], line: false, picking: false, groups: 0 }, desk, false, 1, measure)
  const many = barSize({ value: 'wort '.repeat(80), buttons: ['Speichern'], line: false, picking: false, groups: 0 }, desk, false, 1, measure)
  assert.deepEqual([one.w, one.h, one.lines], [760, 92, 1])
  assert.ok(many.h > one.h && many.w <= 1200 && many.lines === 8)
  const phone = barSize({ value: 'zelt', buttons: [], line: false, picking: false, groups: 0 }, { width: 390, height: 844 }, true, 1, measure)
  assert.deepEqual([phone.w, phone.h], [374, 110])
})

for (const [size, compact] of [[{ width: 1280, height: 800 }, false], [{ width: 390, height: 844 }, true]] as const) {
  test(`Ziele bleiben im Fenster und neben der Leiste, ${size.width} px`, () => {
    const scale = e.scaleOf(size)
    const view = draftTargets(fields, { suggestion: hint(), alternatives: [] }, [1, 1, 1], texts)
    const bar = barSize({ value: 'Plane: vier Meter', buttons: ['woanders', 'in Bahn speichern'], line: false, picking: false, groups: 0 }, size, compact, scale, measure)
    const layout = searchLayout(view.weights, view.lead, compact, bar, size, compact, scale)
    const box = { x: layout.bar.x - layout.bar.w / 2, y: layout.bar.y - layout.bar.h / 2, w: layout.bar.w, h: layout.bar.h }
    fields.forEach((f, i) => {
      const polygons = e.cutouts(layout.frame.dot, size, layout.frame.bounds[i], layout.frame.bounds[i + 1])
      const placed = fitTargets(polygons, f.name, view.words[i], i === view.lead, compact, { size, measure, compact, scale, textScale: scale, obstacles: [box], margins: flowMargins(compact, scale), floor: layout.floor })
      if (i === view.lead) assert.ok(placed && placed.rows.length > 0)
      for (const row of placed?.rows ?? []) {
        assert.ok(row.x >= 0 && row.x <= size.width && row.y >= 0 && row.y + row.p.lh <= size.height)
        assert.ok(row.y + row.p.lh * 0.86 <= box.y || row.y >= box.y + box.h || row.x >= box.x + box.w || row.x < box.x, `Zeile unter der Leiste: ${f.name}`)
      }
    })
  })
}

test('zu langer Text passt nicht, statt überzulaufen', () => {
  const square: e.Polygon = [[0, 0], [300, 0], [300, 300], [0, 300]]
  const o = { size: { width: 300, height: 300 }, measure, compact: false, scale: 1, obstacles: [], fsMin: 20, fsMax: 60, gap: 10 }
  const long = { words: 'wort '.repeat(200).trim().split(' ').map((t) => ({ t })), fs: 20, lh: 30 }
  assert.equal(fitBlock(square, 'Name', [long], o), null)
  const short = fitBlock(square, 'Name', [{ ...long, cut: 2 }], o)
  assert.equal(short?.rows.length, 2)
  assert.equal(short?.rows[1].cut, true)
})
