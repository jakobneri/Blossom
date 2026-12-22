// Gelöschte Einträge: ansehen und wiederherstellen. Nur der Nutzer sieht den Papierkorb.
import { useState } from 'react'
import { errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { navigate } from '../kern/router.ts'
import { useLoad } from '../eintrag/laden.ts'
import { currentLocale, text } from '../texte/index.ts'
import './bearbeiten.css'

const date = (ts: number) => new Date(ts).toLocaleDateString(currentLocale(), { day: 'numeric', month: 'long' })

export default function Papierkorb() {
  const { api } = useNeu()
  const [again, setAgain] = useState(0)
  const [busy, setBusy] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [asking, setAsking] = useState<{ kind: 'note' | 'knowledge'; id: string; version: number; title: string } | null>(null)
  const { data, error: loadError } = useLoad(() => api.entries({ deleted: true, limit: 100 }), 'papierkorb', again)

  const restore = async (kind: 'note' | 'knowledge', id: string, version: number) => {
    setBusy(id)
    setError(null)
    try {
      // Zurück auf die letzte Fassung vor dem Löschen: die neueste, in der der Eintrag noch nicht gelöscht war.
      const newest = (await api.versions(kind, id)).find((f) => !f.deleted)
      if (newest) await api.restoreVersion(kind, id, newest.version, version)
      setAgain(again + 1)
    } catch (e) {
      setError(errorText(text('papierkorb.restore_failed'), e))
    }
    setBusy(null)
  }

  const purge = async () => {
    if (!asking) return
    setBusy(asking.id)
    setError(null)
    try {
      await api.purge(asking.kind, asking.id, asking.version)
      setAsking(null)
      setAgain(again + 1)
    } catch (e) {
      setError(errorText(text('papierkorb.purge_failed'), e))
    }
    setBusy(null)
  }

  return (
    <main className="papierkorb" onKeyDown={(e) => e.key === 'Escape' && !asking && navigate('')}>
      <button type="button" className="zurueck" onClick={() => navigate('')}>
        {text('papierkorb.back')}
      </button>
      <h1>{text('papierkorb.title')}</h1>
      {loadError ? (
        <p role="alert">{errorText(text('kern.load'), loadError)}</p>
      ) : !data ? (
        <p className="leise">{text('kern.loading')}</p>
      ) : data.items.length === 0 ? (
        <p className="leise">{text('papierkorb.empty')}</p>
      ) : (
        <ul>
          {data.items.map((e) => (
            <li key={e.id}>
              <div>
                <b>{e.title}</b>
                <small>{text('papierkorb.deleted', { date: date(e.updated_at) })}</small>
              </div>
              <div className="knoepfe">
                <button type="button" disabled={busy === e.id} onClick={() => restore(e.kind, e.id, e.version)}>
                  {text('papierkorb.restore')}
                </button>
                <button type="button" disabled={busy === e.id} onClick={() => setAsking({ kind: e.kind, id: e.id, version: e.version, title: e.title })}>
                  {text('papierkorb.purge')}
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {asking && (
        <div className="loeschen" role="alertdialog" aria-label={text('papierkorb.purge')} onKeyDown={(e) => e.key === 'Escape' && (e.stopPropagation(), setAsking(null))}>
          <p>{text('papierkorb.purge_ask', { title: asking.title })}</p>
          <div className="knoepfe">
            <button type="button" autoFocus disabled={busy !== null} onClick={purge}>
              {text('papierkorb.purge')}
            </button>
            <button type="button" onClick={() => setAsking(null)}>
              {text('loeschen.cancel')}
            </button>
          </div>
        </div>
      )}
      {error && <p role="alert">{error}</p>}
    </main>
  )
}
