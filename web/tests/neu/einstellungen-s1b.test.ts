import assert from 'node:assert/strict'
import test from 'node:test'
import { describe, formatValue, lastSeen } from '../../src/neu/einstellungen/format.ts'

test('last seen reads as a short sentence', () => {
  const now = Date.UTC(2026, 11, 22, 12, 0)
  assert.equal(lastSeen(null, now), 'noch nie')
  assert.equal(lastSeen(now - 4 * 60_000, now), 'vor 4 Min.')
  assert.equal(lastSeen(now - 5 * 3600_000, now), 'vor 5 Std.')
  assert.equal(lastSeen(new Date(now - 3 * 86400_000).toISOString(), now), 'vor 3 Tagen')
})

test('history entries read in words, a missing value is the default', () => {
  assert.equal(formatValue(null), 'Standard')
  assert.equal(formatValue([0.25, 1, 0.5, 1]), '[0.25, 1, 0.5, 1]')
  const change = { version: 5, at: 0, author: { kind: 'agent' as const, name: 'X' }, undo_of: null, undone_by: null, truncated: false, changes: [{ key: 'ui.colors.calm', old: 100, new: 60 }] }
  assert.equal(describe(change), 'ui.colors.calm von 100 auf 60')
})

test('format: fields show their names, long values are cut', () => {
  assert.equal(formatValue([{ id: 'a', name: 'Privat' }, { id: 'b', name: 'Gaming' }]), '[Privat, Gaming]')
  assert.ok(formatValue('x'.repeat(200)).length <= 60)
})
