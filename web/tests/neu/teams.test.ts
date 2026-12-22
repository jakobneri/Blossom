import assert from 'node:assert/strict'
import test from 'node:test'
import { aktiveId, sortiert, zeileVon } from '../../src/neu/teams/modell.ts'
import { beispielWorkspaces as ws, teamQuelleMock as q } from '../../src/neu/teams/beispiel.ts'
import { TEXTS } from '../../src/neu/texte/index.ts'

test('personal first, teams by name', () => {
  const s = sortiert([...ws].reverse())
  assert.equal(s.persoenlich?.id, 'u1')
  assert.deepEqual(s.teams.map((t) => t.name), ['Chor', 'Werkstatt Nord'])
})

test('rows sum entries, new entries and flag guests and starter fields', async () => {
  const p = zeileVon(ws[0], await q.fields(null))
  assert.equal(p.id, null)
  assert.equal(p.felder, 8)
  assert.equal(p.startfelder, false)
  const chor = zeileVon(ws[2], await q.fields('t2'))
  assert.equal(chor.nurLesen, true)
  assert.equal(chor.startfelder, true)
  assert.equal(zeileVon(ws[1], await q.fields('t1')).startfelder, false)
})

test('a team the user left falls back to personal', () => {
  assert.equal(aktiveId(ws, 'chor'), 'chor')
  assert.equal(aktiveId(ws, 'weg'), null)
  assert.equal(aktiveId(ws, null), null)
})

test('code and teams texts exist in both languages and avoid the word Workspace', () => {
  for (const loc of ['de', 'en'] as const) {
    for (const [k, v] of Object.entries(TEXTS[loc])) {
      if (!k.startsWith('code.') && !k.startsWith('teams.')) continue
      assert.ok(v.length > 0, k)
      assert.ok(!/workspace/i.test(v), k)
    }
  }
  assert.deepEqual(Object.keys(TEXTS.de).filter((k) => /^(code|teams)\./.test(k)), Object.keys(TEXTS.en).filter((k) => /^(code|teams)\./.test(k)))
})
