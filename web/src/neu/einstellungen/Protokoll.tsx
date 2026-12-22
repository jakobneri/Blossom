// Bereich „Agenten“, Teil Protokoll: wer wann was geändert hat (`GET /audit`), neueste zuerst.
import { useEffect, useState } from 'react'
import { errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { auditPage, clientNames } from './netz3.ts'
import type { AuditEntry } from './s3-typen.ts'

const PAGE = 50

/** `note:0190…` wird zu `note 0190`: Die Art und der Anfang der Kennung reichen zum Wiederfinden. */
const shortTarget = (target: string) => {
  const [kind, id] = target.split(':')
  return id ? `${kind} ${id.slice(0, 8)}` : target
}

export default function Protokoll() {
  const [entries, setEntries] = useState<AuditEntry[] | null>(null)
  const [more, setMore] = useState(false)
  const [names, setNames] = useState<Map<string, string>>(new Map())
  const [error, setError] = useState<unknown>(null)
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    let active = true
    auditPage().then(
      (page) => { if (active) { setEntries(page); setMore(page.length >= PAGE) } },
      (e: unknown) => active && setError(e),
    )
    clientNames().then((m) => active && setNames(m), () => undefined)
    return () => { active = false }
  }, [])
  const older = async () => {
    if (!entries?.length) return
    setBusy(true)
    try {
      const page = await auditPage(entries[entries.length - 1].seq)
      setEntries([...entries, ...page])
      setMore(page.length >= PAGE)
      setError(null)
    } catch (e) {
      setError(e)
    }
    setBusy(false)
  }
  if (!entries) return error ? <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p> : <p className="hint">{text('kern.loading')}</p>
  if (!entries.length) return <p className="quiet">{text('einstellungen.audit.none')}</p>
  return (
    <>
      <div className="history"><ul>
        {entries.map((e) => (
          <li key={e.seq}>
            <span className="quiet">{new Date(e.ts).toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' })}</span>{' '}
            {e.client_id ? names.get(e.client_id) ?? text('einstellungen.audit.removed') : text('einstellungen.audit.you')}: {e.action} <span className="quiet">{shortTarget(e.target)}</span>
          </li>
        ))}
      </ul></div>
      {error !== null && <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p>}
      {more && <div className="actions"><button type="button" className="link" disabled={busy} onClick={older}>{text('einstellungen.audit.older')}</button></div>}
    </>
  )
}
