// Sätze für Agenten und Verlauf. Rein, ohne DOM.
import { text } from '../texte/index.ts'
import type { Client, SettingsChange } from './s1b-typen.ts'
import type { BackupStatus } from './s2-typen.ts'

export function lastSeen(value: Client['last_seen'], now = Date.now()): string {
  if (value === null) return text('einstellungen.agents.never')
  const at = typeof value === 'number' ? value : Date.parse(value)
  const minutes = Math.max(1, Math.round((now - at) / 60_000))
  if (minutes < 60) return text('einstellungen.agents.ago_minutes', { count: minutes })
  const hours = Math.round(minutes / 60)
  if (hours < 48) return text('einstellungen.agents.ago_hours', { count: hours })
  return text('einstellungen.agents.ago_days', { count: Math.round(hours / 24) })
}

export const formatValue = (v: unknown): string => (v === null || v === undefined ? text('einstellungen.history.default') : Array.isArray(v) ? `[${v.map(formatValue).join(', ')}]` : typeof v === 'string' ? v : JSON.stringify(v))

export function describe(change: SettingsChange): string {
  return change.changes.map((c) => text('einstellungen.history.change', { key: c.key, old: formatValue(c.old), new: formatValue(c.new) })).join('; ')
}

export const clock = (minute: number) => `${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`
export const minutes = (hhmm: string) => Number(hhmm.slice(0, 2)) * 60 + Number(hhmm.slice(3, 5))

export function backupSentence(s: BackupStatus): string {
  if (!s.last) return text('einstellungen.backup.never')
  const when = new Date(s.last.at).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' })
  return s.last.ok ? text('einstellungen.backup.ok', { when }) : text('einstellungen.backup.failed', { when, message: s.last.message })
}
