// Am Rand eines Eintrags: Ändern, Sperren und frühere Fassungen.
import { useState } from 'react'
import type { EntryDetail } from '../api-typen.ts'
import { errorText, type Fassung } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { currentLocale, text } from '../texte/index.ts'
import { useLoad } from '../eintrag/laden.ts'
import './bearbeiten.css'

interface Props {
  entry: EntryDetail
  editing: boolean
  onEdit: () => void
  /** Zeigt die Zielwahl für diesen Eintrag. */
  onMove: () => void
  /** Der Eintrag hat sich geändert (gesperrt, Fassung zurückgeholt); die Seite lädt neu. */
  onChanged: () => void
}

const when = (ts: number) => new Date(ts).toLocaleString(currentLocale(), { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })

export default function Werkzeug({ entry, editing, onEdit, onMove, onChanged }: Props) {
  const { api } = useNeu()
  const [open, setOpen] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const run = async (job: () => Promise<void>, failed: string) => {
    setBusy(true)
    setError(null)
    try {
      await job()
      onChanged()
    } catch (e) {
      setError(errorText(failed, e))
    }
    setBusy(false)
  }

  return (
    <div className="werkzeug">
      {entry.locked && <p className="gesperrt">{text('bearbeiten.locked')}</p>}
      <div className="knoepfe">
        {!editing && (
          <button type="button" onClick={onEdit}>
            {text('bearbeiten.edit')}
          </button>
        )}
        {entry.placement && (
          <button type="button" onClick={onMove}>
            {text('bearbeiten.move')}
          </button>
        )}
        <button
          type="button"
          disabled={busy}
          aria-pressed={entry.locked}
          onClick={() => run(() => (entry.locked ? api.unlock(entry.kind, entry.id, entry.version) : api.lock(entry.kind, entry.id, entry.version)), text('bearbeiten.lock_failed'))}
        >
          {text(entry.locked ? 'bearbeiten.unlock' : 'bearbeiten.lock')}
        </button>
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)}>
          {text('bearbeiten.versions')}
        </button>
      </div>
      {error && <p role="alert">{error}</p>}
      {open && <Fassungen entry={entry} busy={busy} onRestore={(f) => run(() => api.restoreVersion(entry.kind, entry.id, f.version, entry.version), text('bearbeiten.restore_failed'))} />}
    </div>
  )
}

function Fassungen({ entry, busy, onRestore }: { entry: EntryDetail; busy: boolean; onRestore: (f: Fassung) => void }) {
  const { api } = useNeu()
  const { data, error } = useLoad(() => api.versions(entry.kind, entry.id), `${entry.id}/versionen`, entry.version)
  if (error) return <p role="alert">{errorText(text('bearbeiten.versions'), error)}</p>
  if (!data) return <p className="leise">{text('kern.loading')}</p>
  if (!data.length) return <p className="leise">{text('bearbeiten.versions_none')}</p>
  return (
    <ol className="fassungen">
      {data.map((f) => (
        <li key={f.version}>
          <details>
            <summary>{text('bearbeiten.version_line', { date: when(f.ts), n: f.version })}</summary>
            <p className="fassung-titel">{f.title}</p>
            <p className="fassung-text">{f.text}</p>
            <button type="button" disabled={busy} onClick={() => onRestore(f)}>
              {text('bearbeiten.restore')}
            </button>
          </details>
        </li>
      ))}
    </ol>
  )
}
