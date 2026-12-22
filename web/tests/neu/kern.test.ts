import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import type { FieldsResponse } from '../../src/neu/api-typen.ts'
import { contrast, fieldTones, parseColor, readableText } from '../../src/neu/kern/farben.ts'
import { subPath } from '../../src/neu/kern/router.ts'
import { DEFAULT_UI, PALETTE, readUi } from '../../src/neu/kern/standard.ts'
import { isDark, isEvening } from '../../src/neu/kern/zeit.ts'
import { findPage, type Page } from '../../src/neu/registry.ts'
import { TEXTS, text, type TextKey } from '../../src/neu/texte/index.ts'

const auto = { color_dark: 'auto', text: 'auto', text_dark: 'auto' }
const at = (h: number, m = 0) => new Date(2026, 0, 5, h, m)

test('missing settings fall back to defaults, foreign keys are dropped', () => {
  assert.equal(readUi(undefined), DEFAULT_UI)
  const ui = readUi({ ui: { neu_enabled: true, colors: { accent: '#123456', calm: 40 }, font: { size: 15 }, motion: 3 } })
  assert.equal(ui.neu_enabled, true)
  assert.deepEqual(ui.colors, { ...DEFAULT_UI.colors, calm: 40 })
  assert.deepEqual(ui.motion, DEFAULT_UI.motion)
  assert.ok(!('font' in ui))
  assert.equal(readUi({ ui: { neu_enabled: false } }).neu_enabled, false)
})

test('evening follows the clock, also when it starts after midnight', () => {
  const time = DEFAULT_UI.time
  assert.deepEqual([6, 7, 19, 20, 0].map((h) => isEvening(at(h), time)), [true, false, false, true, true])
  assert.equal(isEvening(at(19, 59), time), false)
  const late = { ...time, day_from: '10:00', evening_from: '01:00' }
  assert.deepEqual([0, 1, 9, 10, 23].map((h) => isEvening(at(h), late)), [false, true, true, false, false])
})

test('dark mode is independent of the weights', () => {
  const dark = (mode: typeof DEFAULT_UI.time.dark, h: number, system: boolean) =>
    isDark(at(h), { ...DEFAULT_UI.time, dark: mode }, system)
  assert.deepEqual([dark('evening', 12, true), dark('evening', 22, false)], [false, true])
  assert.deepEqual([dark('system', 12, true), dark('system', 22, false)], [true, false])
  assert.deepEqual([dark('always', 12, false), dark('never', 22, true)], [true, false])
})

test('colors parse as hex or oklch', () => {
  assert.equal(parseColor(' #FF5A36 '), '#ff5a36')
  assert.equal(parseColor('oklch(1 0 0)'), '#ffffff')
  assert.equal(parseColor('oklch(0% 0 0)'), '#000000')
  for (const bad of ['#fff', 'red', 'oklch(2 0 0)', 'oklch(0.5 0.9 0)', 'oklch(0.5 0.1)']) assert.equal(parseColor(bad), null)
})

test('tones match the example of the contract', () => {
  const example = JSON.parse(
    readFileSync(new URL('../../../docs/neu/beispiele/fields.json', import.meta.url), 'utf8'),
  ) as FieldsResponse
  for (const f of example.fields) assert.deepEqual(fieldTones({ ...auto, color: f.tones.day }), f.tones)
})

test('every palette color stays readable by day and evening', () => {
  for (const color of PALETTE) {
    const t = fieldTones({ ...auto, color })
    for (const s of [t.day, t.day_large]) assert.ok(contrast(s, t.text_day) >= 4.5, `${color} ${s}`)
    for (const s of [t.evening, t.evening_large]) assert.ok(contrast(s, t.text_evening) >= 4.5, `${color} ${s}`)
  }
  assert.equal(readableText('#ffffff'), '#000000')
})

test('calm 0 keeps the full color, own colors win', () => {
  const t = fieldTones({ ...auto, color: '#62b4ff' }, 0)
  assert.equal(t.day_large, t.day)
  assert.equal(t.evening_large, t.evening)
  const own = fieldTones({ color: '#62b4ff', color_dark: '#102030', text: '#111111', text_dark: '#eeeeee' })
  assert.deepEqual([own.evening, own.text_day, own.text_evening], ['#102030', '#111111', '#eeeeee'])
})

test('paths and pages', () => {
  assert.deepEqual(['/neu', '/neu/', '/neu/a/b/'].map(subPath), ['', '', 'a/b'])
  const page = (path: string): Page => ({ path, title: 'kern.fields', component: () => null })
  const pages = [page(''), page('einstellungen'), page('einstellungen/felder')]
  assert.equal(findPage('', pages)?.path, '')
  assert.equal(findPage('einstellungen/farben', pages)?.path, 'einstellungen')
  assert.equal(findPage('einstellungen/felder/x', pages)?.path, 'einstellungen/felder')
  assert.equal(findPage('einstellungenx', pages), null)
})

test('texts follow the glossary', () => {
  assert.equal(text('kern.failed', { action: 'Speichern', reason: 'keine Verbindung' }, 'de'), 'Speichern fehlgeschlagen: keine Verbindung')
  const banned = /Notiz|Wissen|merken|vergessen|aufräumen|Workspace|Dublette|wirklich|[–—]|\d%/i
  for (const [key, value] of Object.entries(TEXTS.de)) assert.doesNotMatch(value, banned, key)
  for (const key of Object.keys(TEXTS.de) as TextKey[]) {
    const vars = (s: string) => [...s.matchAll(/\{\w+\}/g)].map(String).sort()
    assert.deepEqual(vars(TEXTS.en[key]), vars(TEXTS.de[key]), key)
  }
})
