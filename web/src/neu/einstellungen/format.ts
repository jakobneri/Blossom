// Sätze für Agenten und Verlauf. Rein, ohne DOM.
import { text } from '../texte/index.ts'
import type { Client, SettingsChange } from './s1b-typen.ts'
import type { BackupStatus, Schedules } from './s2-typen.ts'

export function lastSeen(value: Client['last_seen'], now = Date.now()): string {
  if (value === null) return text('einstellungen.agents.never')
  const at = typeof value === 'number' ? value : Date.parse(value)
  const minutes = Math.max(1, Math.round((now - at) / 60_000))
  if (minutes < 60) return text('einstellungen.agents.ago_minutes', { count: minutes })
  const hours = Math.round(minutes / 60)
  if (hours < 48) return text('einstellungen.agents.ago_hours', { count: hours })
  return text('einstellungen.agents.ago_days', { count: Math.round(hours / 24) })
}

const SHORT = 60
const short = (t: string) => (t.length > SHORT ? `${t.slice(0, SHORT - 1)}…` : t)

/** Ein Wert für einen Satz: lange Listen und Texte werden gekürzt, Felder erscheinen mit ihren Namen. */
export function formatValue(v: unknown): string {
  if (v === null || v === undefined) return text('einstellungen.history.default')
  if (Array.isArray(v)) {
    const named = v.every((x) => typeof x === 'object' && x !== null && typeof (x as { name?: unknown }).name === 'string')
    return short(`[${v.map((x) => (named && v.length ? (x as { name: string }).name : formatValue(x))).join(', ')}]`)
  }
  return short(typeof v === 'string' ? v : JSON.stringify(v))
}

export function describe(change: SettingsChange): string {
  return change.changes.map((c) => text('einstellungen.history.change', { key: c.key, old: formatValue(c.old), new: formatValue(c.new) })).join('; ')
}

export const clock = (minute: number) => `${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`
export const minutes = (hhmm: string) => Number(hhmm.slice(0, 2)) * 60 + Number(hhmm.slice(3, 5))

const moment = (at: number) => new Date(at).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' })

export function backupSentence(s: BackupStatus): string {
  if (!s.last) return text('einstellungen.backup.never')
  const when = moment(s.last.at)
  if (s.last.ok) return text('einstellungen.backup.ok', { when })
  // Den abgelaufenen Zugang erklärt ein eigener Satz beim Ziel, mit dem Weg zum Neuverbinden.
  if (s.last.reconnect) return text('einstellungen.backup.failed_access', { when })
  return text('einstellungen.backup.failed', { when, message: s.last.message })
}

/** Nach einem Fehlschlag: wann es zuletzt geklappt hat. */
export function lastGoodBackup(s: BackupStatus): string | null {
  if (!s.last || s.last.ok || !s.last.last_ok_at) return null
  return text('einstellungen.backup.last_ok', { when: moment(s.last.last_ok_at) })
}

/** Zeitplan mit der Zeitzone dieses Browsers, der Server rechnet damit in UTC um. */
export const inLocalTime = (s: Schedules, offset = -new Date().getTimezoneOffset()): Schedules => ({ ...s, utc_offset_min: offset })
