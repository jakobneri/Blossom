// Am Rand eines Eintrags: Ändern, Sperren und frühere Fassungen.
import { useState, type CSSProperties } from 'react'
import type { EntryDetail } from '../api-typen.ts'
import { errorText, type Fassung } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { useBereich } from '../kern/bereich.ts'
import { currentLocale, text } from '../texte/index.ts'
import { useLoad } from '../eintrag/laden.ts'
import Symbol from '../kern/Symbol.tsx'
import { TeilenFeld, TeilenKnopf } from './Teilen.tsx'
import Unten from '../kern/Unten.tsx'
import './bearbeiten.css'

interface Props {
  /** Farbe des Feldes für die Leiste unten. */
  paint?: CSSProperties
  entry: EntryDetail
  editing: boolean
  onEdit: () => void
  /** Zeigt die Zielwahl für diesen Eintrag. */
  onMove: () => void
  /** Der Eintrag ist gelöscht; die Seite geht zurück. */
  onDeleted: () => void
  /** Der Eintrag hat sich geändert (gesperrt, Fassung wiederhergestellt); die Seite lädt neu. */
  onChanged: () => void
}

const when = (ts: number) => new Date(ts).toLocaleString(currentLocale(), { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })

export default function Werkzeug({ paint, entry, editing, onEdit, onMove, onDeleted, onChanged }: Props) {
  const { api } = useNeu()
  const nurLesen = useBereich().nurLesen
  const [open, setOpen] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [asking, setAsking] = useState(false)
  const [sharing, setSharing] = useState(false)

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

  if (nurLesen) return <p className="gesperrt">{text('bereich.guestNote')}</p>

  return (
    <div className="werkzeug">
      {entry.locked && <p className="gesperrt">{text('bearbeiten.locked')}</p>}
      <div className="oben">
        <button
          type="button"
          disabled={busy}
          aria-pressed={entry.locked}
          aria-label={text(entry.locked ? 'bearbeiten.unlock' : 'bearbeiten.lock')}
          title={text(entry.locked ? 'bearbeiten.unlock' : 'bearbeiten.lock')}
          onClick={() => run(() => (entry.locked ? api.unlock(entry.kind, entry.id, entry.version) : api.lock(entry.kind, entry.id, entry.version)), text('bearbeiten.lock_failed'))}
        >
          <span className="wort">{text(entry.locked ? 'bearbeiten.unlock' : 'bearbeiten.lock')}</span>
          <Symbol name={entry.locked ? 'lock' : 'unlock'} />
        </button>
        <button type="button" aria-expanded={open} aria-label={text('bearbeiten.versions')} title={text('bearbeiten.versions')} onClick={() => setOpen(!open)}>
          <span className="wort">{text('bearbeiten.versions')}</span>
          <Symbol name="history" />
        </button>
        {entry.deleted_at == null && <TeilenKnopf open={sharing} onToggle={() => setSharing(!sharing)} />}
      </div>
      {sharing && entry.deleted_at == null && <TeilenFeld entry={entry} onMoved={onDeleted} onClose={() => setSharing(false)} />}
      {!editing && (
        <Unten className="knoepfe" paint={paint}>
          <button type="button" aria-label={text('bearbeiten.edit')} title={text('bearbeiten.edit')} onClick={onEdit}>
            <span className="wort">{text('bearbeiten.edit')}</span>
            <Symbol name="edit" />
          </button>
          {entry.placement && (
            <button type="button" aria-label={text('bearbeiten.move')} title={text('bearbeiten.move')} onClick={onMove}>
              <span className="wort">{text('bearbeiten.move')}</span>
              <Symbol name="move" />
            </button>
          )}
          {!asking && (
            <button type="button" aria-label={text('loeschen.button')} title={text('loeschen.button')} onClick={() => setAsking(true)}>
              <span className="wort">{text('loeschen.button')}</span>
              <Symbol name="delete" />
            </button>
          )}
        </Unten>
      )}
      {asking && (
        <div className="loeschen" role="alertdialog" aria-label={text('loeschen.button')} onKeyDown={(e) => e.key === 'Escape' && (e.stopPropagation(), setAsking(false))}>
          <p>{text('loeschen.ask')}</p>
          <div className="knoepfe">
            <button
              type="button"
              autoFocus
              disabled={busy}
              onClick={async () => {
                setBusy(true)
                setError(null)
                try {
                  await api.remove(entry.kind, entry.id, entry.version)
                  onDeleted()
                } catch (e) {
                  setError(errorText(text('loeschen.failed'), e))
                  setBusy(false)
                }
              }}
            >
              {text('loeschen.confirm')}
            </button>
            <button type="button" onClick={() => setAsking(false)}>
              {text('loeschen.cancel')}
            </button>
          </div>
        </div>
      )}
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
            {f.von && <p className="leise">{text('bearbeiten.version_by', { name: f.von })}</p>}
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
