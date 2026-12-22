// Bereich „Server“: was gerade läuft, in Sätzen (`GET /health`).
import { useEffect, useState } from 'react'
import { errorText, request } from '../kern/api.ts'
import { text } from '../texte/index.ts'

export interface Health {
  status: string
  version: string
  uptime_secs: number
  rss_bytes: number | null
  embed_model: 'disabled' | 'unloaded' | 'loaded' | 'failed'
  embedded_chunks: [number, number] | null
  database: { ok: boolean; schema_version: number | null }
}

const MOCK: Health = {
  status: 'ok',
  version: '0.0.0',
  uptime_secs: 6 * 86400,
  rss_bytes: 48 * 1024 * 1024,
  embed_model: 'unloaded',
  embedded_chunks: [980, 1000],
  database: { ok: true, schema_version: 31 },
}

export async function loadHealth(): Promise<Health> {
  if (import.meta.env.DEV && sessionStorage.getItem('neu_mock') === '1') return MOCK
  return request<Health>('GET', '/health')
}

export function uptimeText(seconds: number): string {
  const days = Math.floor(seconds / 86400)
  if (days >= 1) return text(days === 1 ? 'einstellungen.server.days_one' : 'einstellungen.server.days', { count: days })
  const hours = Math.floor(seconds / 3600)
  if (hours >= 1) return text(hours === 1 ? 'einstellungen.server.hours_one' : 'einstellungen.server.hours', { count: hours })
  const minutes = Math.max(1, Math.floor(seconds / 60))
  return text(minutes === 1 ? 'einstellungen.server.minutes_one' : 'einstellungen.server.minutes', { count: minutes })
}

export function serverSummary(h: Health): string {
  const memory = h.rss_bytes === null ? '' : text('einstellungen.server.memory', { mb: Math.round(h.rss_bytes / 1048576) })
  return [text('einstellungen.server.running', { version: h.version, uptime: uptimeText(h.uptime_secs) }), memory]
    .filter(Boolean)
    .join(', ')
}

export default function Server() {
  const [health, setHealth] = useState<Health | null>(null)
  const [error, setError] = useState<unknown>(null)
  useEffect(() => {
    let active = true
    loadHealth().then(
      (h) => active && setHealth(h),
      (e: unknown) => active && setError(e),
    )
    return () => {
      active = false
    }
  }, [])

  if (error) return <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p>
  if (!health) return <p className="hint">{text('kern.loading')}</p>
  const lines = [
    serverSummary(health),
    text(health.database.ok ? 'einstellungen.server.db_ok' : 'einstellungen.server.db_failed', { schema: health.database.schema_version ?? 0 }),
    text(`einstellungen.server.model.${health.embed_model}`),
    health.embedded_chunks && text('einstellungen.server.chunks', { done: health.embedded_chunks[0], all: health.embedded_chunks[1] }),
  ].filter((l): l is string => Boolean(l))
  return (
    <ul className="sentences">
      {lines.map((l) => <li key={l}>{l}</li>)}
    </ul>
  )
}
