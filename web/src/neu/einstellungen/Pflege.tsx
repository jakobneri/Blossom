// Bereich „Pflege“: Duplikate, Widersprüche und abgelaufene Einträge als Hinweise.
import { useCallback, useEffect, useRef, useState } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { expire, keepOnly, maintenance, revive } from './netz2.ts'
import type { Knowledge, Maintenance, Pair } from './s2-typen.ts'

const LATER = 'neu_pflege_spaeter'
const loadLater = (): Set<string> => {
  try {
    return new Set(JSON.parse(localStorage.getItem(LATER) ?? '[]') as string[])
  } catch {
    return new Set()
  }
}

const short = (s: string) => (s.length > 220 ? `${s.slice(0, 220)} …` : s)
const key = (p: Pair) => `${p.a.id}:${p.b.id}`

export default function Pflege() {
  const [report, setReport] = useState<Maintenance | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [later, setLater] = useState(loadLater)
  const busy = useRef(false)

  const load = useCallback(async () => {
    try {
      setReport(await maintenance())
    } catch (e) {
      setError(e)
    }
  }, [])
  useEffect(() => {
    void load()
  }, [load])

  // Nach jeder Aktion neu laden, auch nach einem Fehler: Der Eintrag kann sich inzwischen geändert haben.
  const act = async (action: () => Promise<void>) => {
    if (busy.current) return
    busy.current = true
    try {
      await action()
      setError(null)
    } catch (e) {
      setError(e)
    }
    await load()
    busy.current = false
  }
  const defer = (id: string) => {
    const next = new Set(later).add(id)
    setLater(next)
    try {
      localStorage.setItem(LATER, JSON.stringify([...next]))
    } catch {
      /* ohne Speicher gilt „später“ nur bis zum Neuladen */
    }
  }

  if (!report) return error ? <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p> : <p className="hint">{text('kern.loading')}</p>
  const dups = report.possible_duplicates.items.filter((p) => !later.has(key(p)))
  const conflicts = report.possible_conflicts.items.filter((p) => !later.has(key(p)))
  const expired = report.expired.items.filter((k) => !later.has(k.id))
  const changed = error instanceof ApiError && error.status === 409
  const none = !dups.length && !conflicts.length && !expired.length
  return (
    <div className="care">
      {error !== null && <p className="hint warn" role="alert">{changed ? text('einstellungen.conflict') : errorText(text('einstellungen.care.acting'), error)}</p>}
      {none && <p className="quiet">{text('einstellungen.care.none')}</p>}
      {dups.length > 0 && <h2>{text('einstellungen.care.duplicates', { count: dups.length })}</h2>}
      {dups.map((p) => (
        <Hint key={key(p)} a={p.a} b={p.b} labelA="einstellungen.care.entry_a" labelB="einstellungen.care.entry_b">
          <button type="button" className="link strong" onClick={() => act(() => keepOnly(p.b))}>{text('einstellungen.care.keep_a')}</button>
          <button type="button" className="link strong" onClick={() => act(() => keepOnly(p.a))}>{text('einstellungen.care.keep_b')}</button>
          <button type="button" className="link" onClick={() => defer(key(p))}>{text('einstellungen.care.later')}</button>
        </Hint>
      ))}
      {conflicts.length > 0 && <h2>{text('einstellungen.care.conflicts', { count: conflicts.length })}</h2>}
      {conflicts.map((p) => {
        const [older, newer] = p.a.updated_at <= p.b.updated_at ? [p.a, p.b] : [p.b, p.a]
        return (
          <Hint key={key(p)} a={older} b={newer} labelA="einstellungen.care.older" labelB="einstellungen.care.newer">
            <button type="button" className="link strong" onClick={() => act(() => expire(older))}>{text('einstellungen.care.replace')}</button>
            <button type="button" className="link" onClick={() => defer(key(p))}>{text('einstellungen.care.both')}</button>
          </Hint>
        )
      })}
      {expired.length > 0 && <h2>{text('einstellungen.care.expired', { count: expired.length })}</h2>}
      {expired.map((k) => (
        <Hint key={k.id} a={k}>
          <button type="button" className="link strong" onClick={() => act(() => revive(k))}>{text('einstellungen.care.valid')}</button>
          <button type="button" className="link" onClick={() => defer(k.id)}>{text('einstellungen.care.later')}</button>
        </Hint>
      ))}
    </div>
  )
}

function Hint({ a, b, labelA, labelB, children }: { a: Knowledge; b?: Knowledge; labelA?: Parameters<typeof text>[0]; labelB?: Parameters<typeof text>[0]; children: React.ReactNode }) {
  return (
    <article className="hint-card">
      <p>{labelA && <span className="quiet">{text(labelA)}: </span>}{short(a.content)}</p>
      {b && <p>{labelB && <span className="quiet">{text(labelB)}: </span>}{short(b.content)}</p>}
      <div className="actions">{children}</div>
    </article>
  )
}
