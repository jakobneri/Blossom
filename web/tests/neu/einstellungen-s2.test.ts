import assert from 'node:assert/strict'
import test from 'node:test'
import { backupSentence, clock, minutes } from '../../src/neu/einstellungen/format.ts'
import { statSentences } from '../../src/neu/einstellungen/statistik.ts'

test('schedule times convert both ways', () => {
  assert.equal(clock(240), '04:00')
  assert.equal(clock(19 * 60 + 5), '19:05')
  assert.equal(minutes('04:30'), 270)
})

test('backup state reads as a sentence', () => {
  const base = { restic: true, drive_available: true, drive_connected: false, password_set: true, running: false, repository: 'x' }
  assert.equal(backupSentence({ ...base, last: null }), 'Es wurde noch nie gesichert.')
  assert.match(backupSentence({ ...base, last: { at: 0, ok: false, message: 'kein Platz' } }), /fehlgeschlagen: kein Platz/)
})

test('statistics come as whole sentences', () => {
  const lines = statSentences({
    overview: { requests: 10, searches: 4, p95_ms: 41.6 },
    search: { count: 4, zero_hit_rate: 0.25 },
    embed: { max_rss_bytes: 100 * 1048576 },
    growth: { notes: 2, knowledge: 3, entities: 1 },
  })
  assert.deepEqual(lines, ['5 Einträge zu 1 Themen.', '4 Suchen in 30 Tagen, 75 % mit Treffer.', 'Antworten kommen in 95 % der Fälle unter 42 ms.', 'Spitze beim Speicher: 100 MB.'])
})
