import assert from 'node:assert/strict'
import test from 'node:test'
import type { EntryDetail, EntryHit, FieldSearch } from '../../src/neu/api-typen.ts'
import * as e from '../../src/neu/felder/engine.ts'
import { balance, flowMargins, wordWidth, type Row } from '../../src/neu/felder/fluss.ts'
import type { Measure } from '../../src/neu/felder/satz.ts'
import { barSize, searchLayout } from '../../src/neu/felder/suche.ts'
import { fitHits, hitsOf, parts, queryWords, toWords } from '../../src/neu/felder/treffer.ts'

const measure: Measure = { name: (t) => t.length * 55, body: (t, bold) => t.length * (bold ? 55 : 50) }
const entry = (id: string, field: string | null, title: string, text: string) =>
  ({ kind: 'note', id, title, text, snippet: text, placement: field && { field, topic: null, origin: 'user', confidence: null } }) as unknown as EntryDetail & EntryHit

const steps = entry('a', 'garten', 'Pumpe entlüften', 'Vor dem Winter die Pumpe leeren:\n1. Hahn schließen.\n2. Ventil öffnen. `pumpe leeren --alle`')
const other = entry('b', 'garten', 'Schlauch', 'Der Schlauch an der **Pumpe** ist undicht.')
const loose = entry('c', null, 'Pumpe leihen', 'Bis Sonntag.')
const search = {
  query: 'pumpe',
  groups: [
    { field: 'garten', share: 1, total: 2, more: false, hits: [steps, other] },
    { field: null, share: 0, total: 1, more: false, hits: [loose] },
  ],
  best: steps,
} as unknown as FieldSearch

test('Fundstellen werden im Wort markiert', () => {
  assert.deepEqual(parts('Gartenpumpe', ['pumpe']), [{ t: 'Garten', hit: false }, { t: 'pumpe', hit: true }])
  assert.equal(parts('Beet', ['pumpe']), undefined)
  assert.deepEqual(parts('c++', ['c++']), [{ t: 'c++', hit: true }])
  assert.deepEqual(queryWords(' Pumpe  a leeren '), ['pumpe', 'leeren'])
})

test('Befehle bleiben ganz, kopieren beim Antippen und behalten ihr Satzzeichen', () => {
  const words = toWords('Erst `pumpe leeren --alle`, dann [[Schlauch]] **prüfen**.', ['leeren'])
  assert.deepEqual(words.map((w) => w.t), ['Erst', 'pumpe leeren --alle', 'dann', 'Schlauch', 'prüfen.'])
  assert.deepEqual([words[1].look, words[1].act, words[1].after], ['code', { copy: 'pumpe leeren --alle' }, ','])
  assert.equal(words[4].parts?.[0].hit, true)
  // Ein einzelner Akzent ist kein Befehl.
  assert.ok(toWords('5` lang', []).every((w) => !w.look))
})

test('bester Treffer zuerst, mit Schritten; ohne Feld nicht dabei', () => {
  const hits = hitsOf(search, 'garten')
  assert.equal(hits.length, 2)
  assert.deepEqual(hits[0].act, { open: { kind: 'note', id: 'a' } })
  assert.equal(hits[0].steps.length, 2)
  assert.equal(hits[0].steps[1].at(-1)?.look, 'code')
  assert.equal(hits[1].steps.length, 0)
  assert.equal(hitsOf(search, 'reisen').length, 0)
})

for (const [size, compact] of [[{ width: 1280, height: 800 }, false], [{ width: 390, height: 844 }, true]] as const) {
  test(`Treffer liegen im Feld und neben der Leiste, ${size.width} px`, () => {
    const scale = e.scaleOf(size)
    const bar = barSize({ value: 'pumpe', buttons: ['Speichern'], line: false, picking: false, groups: 1 }, size, compact, scale, measure)
    const layout = searchLayout([0.8, 0.05, 0.15], 0, false, bar, size, compact, scale)
    const box = { x: layout.bar.x - layout.bar.w / 2, y: layout.bar.y - layout.bar.h / 2, w: layout.bar.w, h: layout.bar.h }
    const polygons = e.cutouts(layout.frame.dot, size, layout.frame.bounds[0], layout.frame.bounds[1])
    const block = fitHits(polygons, null, 'Garten', hitsOf(search, 'garten'), true, {
      size, measure, compact, scale, textScale: scale, obstacles: [box], bar: box, margins: flowMargins(compact, scale), floor: layout.floor,
    })
    assert.ok(block && block.rows.length > 3)
    for (const r of block.rows) {
      const width = r.words.reduce((sum, w) => sum + wordWidth(w, r.p, measure), 0)
      const middle = r.y + r.p.lh / 2
      const from = r.right ? r.x - width : r.x
      assert.ok(from >= 0 && from + width <= size.width + 1 && r.y + r.p.lh <= size.height)
      assert.equal(e.fieldAt(layout.frame, [from + 1, middle]), 0)
      assert.ok(r.y + r.p.lh * 0.86 <= box.y + 1 || r.y >= box.y + box.h || from >= box.x + box.w || from + width <= box.x + 1, 'Zeile unter der Leiste')
    }
  })
}

test('Leiste wächst mit den Treffern ohne Feld', () => {
  const size = { width: 1280, height: 800 }
  const of = (groups: number) => barSize({ value: 'pumpe', buttons: [], line: false, picking: false, groups }, size, false, 1, measure).h
  assert.deepEqual([of(0), of(1), of(2)], [92, 140, 188])
})

test('Überschrift bricht gleichmäßig um, im Text bleibt kein kurzes Wort allein', () => {
  const p = { words: [], fs: 20, lh: 24, title: true }
  const row = (words: string[], over = {}): Row => ({ x: 0, y: 0, right: false, words: words.map((t) => ({ t })), p: { ...p, ...over }, room: 400, cut: false })
  const title = [row(['Pumpe', 'vor', 'dem', 'Winter']), row(['leeren'])]
  title[1].p = title[0].p
  balance(title, measure)
  assert.deepEqual(title.map((r) => r.words.length), [3, 2])
  const text = [row(['eins', 'zwei', 'drei'], { title: false }), row(['Haus.'])]
  text[1].p = text[0].p
  balance(text, measure)
  assert.deepEqual(text.map((r) => r.words.length), [2, 2])
})
