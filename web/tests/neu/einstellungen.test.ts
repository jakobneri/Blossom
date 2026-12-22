import assert from 'node:assert/strict'
import test from 'node:test'
import { fromRaw, makeId, newField, setValue, valueOf } from '../../src/neu/einstellungen/daten.ts'
import { findItems } from '../../src/neu/einstellungen/suche.ts'
import { DEFAULT_UI } from '../../src/neu/kern/standard.ts'
import { TEXTS } from '../../src/neu/texte/index.ts'

test('keys address nested values and fields by id', () => {
  const tree = { ui: DEFAULT_UI }
  assert.deepEqual(valueOf(tree, 'ui.motion.open.curve'), [0.25, 1, 0.5, 1])
  assert.equal(valueOf(tree, 'ui.fields.gaming.color'), '#b79fff')
  const changed = setValue(tree, 'ui.fields.gaming.color', '#62b4ff')
  assert.equal(valueOf(changed, 'ui.fields.gaming.color'), '#62b4ff')
  assert.equal(valueOf(tree, 'ui.fields.gaming.color'), '#b79fff', 'original stays untouched')
  assert.equal(setValue(tree, 'ui.fields.gibt-es-nicht.color', '#000000'), tree)
  assert.equal(valueOf(setValue(tree, 'ui.motion.speed', 150), 'ui.motion.speed'), 150)
})

test('field ids follow the server rule', () => {
  assert.equal(makeId('Größe & Maß', []), 'groesse-mass')
  assert.equal(makeId('Reisen', ['reisen']), 'reisen-2')
  assert.equal(makeId('Reisen', ['reisen', 'reisen-2']), 'reisen-3')
  assert.equal(makeId('!!!', []), 'feld')
})

test('a new field takes the next free palette color', () => {
  const field = newField(DEFAULT_UI.fields)
  assert.equal(field.color, '#ffc629')
  assert.equal(field.color_dark, 'auto')
})

test('loading fills defaults and reads the editor section', () => {
  const loaded = fromRaw({ version: 3, values: { ui: { side: 'left' }, editor: { autosave_ms: 1200 } }, changed: ['ui.side'] })
  assert.equal(loaded.ui.side, 'left')
  assert.equal(loaded.ui.motion.open.duration_ms, 640)
  assert.deepEqual(loaded.editor, { font_size: 15, line_wrap: true, autosave_ms: 1200 })
  assert.deepEqual(loaded.hints, [])
})

test('search needs every word and also finds keywords', () => {
  const items = [
    { id: 'ui.time.dark', group: 'einstellungen.group.light' as const, label: 'einstellungen.light' as const, words: ['dark', 'nacht'] },
    { id: 'ui.fonts.size', group: 'einstellungen.group.fonts' as const, label: 'einstellungen.font.size' as const, words: ['zoom'] },
  ]
  assert.deepEqual(findItems('nacht', items).map((i) => i.id), ['ui.time.dark'])
  assert.deepEqual(findItems('schrift zoom', items).map((i) => i.id), ['ui.fonts.size'])
  assert.deepEqual(findItems('nacht zoom', items), [])
  assert.deepEqual(findItems('  ', items), [])
})

test('settings texts follow the glossary', () => {
  const banned = [/\bmerken\b/i, /\bgemerkt\b/i, /\bvergessen\b/i, /aufräumen/i, /hauptthema/i, /notiz/i, /workspace/i, /—|–/]
  for (const [key, value] of Object.entries(TEXTS.de)) {
    if (!key.startsWith('einstellungen.')) continue
    for (const pattern of banned) assert.ok(!pattern.test(value), `${key}: ${value}`)
    assert.ok(!/\d%/.test(value), `${key}: Zahl und % mit Leerzeichen`)
  }
})
