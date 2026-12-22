import assert from 'node:assert/strict'
import test from 'node:test'
import { beispielAnsicht as a } from '../../src/neu/code/beispiel.ts'
import { bezugVon, detailVon, reichweiteVon, stellenSuchen } from '../../src/neu/code/modell.ts'

test('relations map to the four kinds', () => {
  assert.equal(bezugVon('calls'), 'ruft')
  assert.equal(bezugVon('imports_from'), 'importiert')
  assert.equal(bezugVon('contains'), 'enthaelt')
  assert.equal(bezugVon('references'), 'nutzt')
})

test('known callers: tests come last, unknown key gives null', () => {
  const d = detailVon(a, 'suchen')!
  assert.deepEqual(d.aufrufer.map((s) => s.key), ['antwort', 'test_suchen'])
  assert.deepEqual(d.ruftAuf.map((s) => s.key), ['Lager::lesen'])
  assert.equal(d.eltern?.key, 'f:dienst')
  assert.equal(detailVon(a, 'gibt-es-nicht'), null)
})

test('reach counts at least two steps and ignores locations outside the repo', () => {
  const r = reichweiteVon(a, 'Lager::lesen')
  // suchen (1), dann antwort und test_suchen (2)
  assert.deepEqual(r, { direkt: 1, stellen: 3, dateien: 3 })
  assert.equal(detailVon(a, 'f:lager')!.reichweite, null)
})

test('methods count their parent through the children', () => {
  const d = detailVon(a, 'Lager')!
  assert.deepEqual(d.kinder.map((s) => s.name), ['Lager::lesen', 'Lager::schreiben'])
  assert.ok(d.reichweite!.stellen >= 3)
})

test('search ranks exact before prefix before substring, files last on ties', () => {
  assert.deepEqual(stellenSuchen(a, 'suchen').map((s) => s.key), ['suchen', 'test_suchen'])
  assert.equal(stellenSuchen(a, '   ').length, 0)
  assert.equal(stellenSuchen(a, 'lager')[0].key, 'Lager')
})

test('outside locations are listed but not counted as reach', () => {
  const d = detailVon(a, 'f:lager')!
  assert.deepEqual(d.importiert.map((s) => s.datei), [null])
})
