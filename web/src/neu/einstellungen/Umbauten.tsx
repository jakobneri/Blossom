// Protokoll der Umbauten (ADR 0033): was Blossom an den Feldern geändert hat und warum, mit Rücknahme.
import { useCallback, useEffect, useState } from 'react'
import { request } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import type { SettingsApi } from './daten.ts'

interface Umbau {
  id: string
  kind: 'merge' | 'split' | 'dissolve'
  summary: {
    from?: { name: string }
    into?: { name: string } | null
    field?: { name: string }
    entries?: number
    similarity?: number
  }
  created_at: number
  undone_at: number | null
}

function sentence(u: Umbau): string {
  const s = u.summary
  const entries = s.entries ?? 0
  if (u.kind === 'merge') return text('einstellungen.reshape.merge', { from: s.from?.name ?? '', into: s.into?.name ?? '', entries, pct: Math.round((s.similarity ?? 0) * 100) })
  if (u.kind === 'split') return text('einstellungen.reshape.split', { into: s.into?.name ?? '', field: s.field?.name ?? '', entries })
  return s.into
    ? text('einstellungen.reshape.dissolve_into', { field: s.field?.name ?? '', into: s.into.name, entries })
    : text('einstellungen.reshape.dissolve_free', { field: s.field?.name ?? '', entries })
}

export default function Umbauten({ c }: { c: SettingsApi }) {
  const [list, setList] = useState<Umbau[] | null>(null)
  const [failed, setFailed] = useState(false)
  const load = useCallback(async () => {
    try {
      setList(await request<Umbau[]>('GET', '/fields/reshapes'))
    } catch {
      setList([])
    }
  }, [])
  useEffect(() => {
    void load()
  }, [load])
  const undo = async (id: string) => {
    setFailed(false)
    try {
      await request('POST', `/fields/reshapes/${id}/undo`)
      await c.reload()
      await load()
    } catch {
      setFailed(true)
    }
  }
  if (!list) return null
  return (
    <section className="reshapes" aria-label={text('einstellungen.reshape.title')}>
      <h3 className="label">{text('einstellungen.reshape.title')}</h3>
      {list.length === 0 && <p className="hint">{text('einstellungen.reshape.none')}</p>}
      {failed && <p className="hint warn" role="alert">{text('einstellungen.reshape.failed')}</p>}
      <ul>
        {list.map((u) => (
          <li key={u.id}>
            <span className="quiet">{new Date(u.created_at).toLocaleDateString()}</span> {sentence(u)}{' '}
            {u.undone_at ? (
              <span className="quiet">({text('einstellungen.reshape.undone')})</span>
            ) : (
              <button type="button" className="link" onClick={() => void undo(u.id)}>
                {text('einstellungen.reshape.undo')}
              </button>
            )}
          </li>
        ))}
      </ul>
    </section>
  )
}
