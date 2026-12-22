// Statistik in ganzen Sätzen für die Übersicht („Läuft.“).
import { text } from '../texte/index.ts'
import type { Stats } from './s2-typen.ts'

export function statSentences(s: Stats): string[] {
  const entries = s.growth.notes + s.growth.knowledge
  const out = [text('einstellungen.stats.entries', { count: entries, topics: s.growth.entities })]
  if (s.search.count > 0) out.push(text('einstellungen.stats.searches', { count: s.search.count, found: Math.round((1 - s.search.zero_hit_rate) * 100) }))
  out.push(text('einstellungen.stats.speed', { ms: Math.round(s.overview.p95_ms) }))
  const rss = s.embed.max_rss_bytes
  if (rss) out.push(text('einstellungen.stats.memory', { mb: Math.round(rss / 1048576) }))
  return out
}
