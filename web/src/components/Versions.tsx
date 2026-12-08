import { useEffect, useState, type ReactNode } from 'react'
import { ApiError, formatTime, type Id, type Revision } from '../api.ts'

export interface VersionsProps<T> {
  id: Id
  currentVersion: number
  loadRevisions: (id: Id) => Promise<Revision<T>[]>
  restoreRevision: (id: Id, rev: number, version: number) => Promise<T>
  onRestored: (restored: T) => void
  onConflict?: () => void
  renderPreview: (rev: Revision<T>) => ReactNode
  clientNames?: ReadonlyMap<Id, string>
  initialError?: string
}

/** Gemeinsame Versionsliste für Notizen und Agent-Wissen (Ausklappen, Vorschau, Wiederherstellen). */
export default function Versions<T>({
  id,
  currentVersion,
  loadRevisions,
  restoreRevision,
  onRestored,
  onConflict,
  renderPreview,
  clientNames,
  initialError,
}: VersionsProps<T>) {
  const [revs, setRevs] = useState<Revision<T>[] | null>(null)
  const [open, setOpen] = useState<number | null>(null)
  const [error, setError] = useState(initialError ?? '')
  const [restoringRev, setRestoringRev] = useState<number | null>(null)
  const [reload, setReload] = useState(0)

  useEffect(() => {
    let stale = false
    loadRevisions(id)
      .then((r) => {
        if (!stale) setRevs([...r].sort((a, b) => b.version - a.version))
      })
      .catch((e: Error) => {
        if (!stale) setError(e.message)
      })
    return () => {
      stale = true
    }
  }, [id, currentVersion, reload, loadRevisions])

  const restore = async (rev: number) => {
    if (restoringRev !== null) return
    if (!confirm(`Version ${rev} wiederherstellen? Der aktuelle Stand bleibt als Version erhalten.`)) return
    setRestoringRev(rev)
    setError('')
    try {
      const restored = await restoreRevision(id, rev, currentVersion)
      onRestored(restored)
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        setError('Konflikt: Der Eintrag wurde inzwischen geändert und neu geladen.')
        setReload((r) => r + 1)
        onConflict?.()
      } else {
        setError((e as Error).message)
      }
    } finally {
      setRestoringRev(null)
    }
  }

  if (!revs && !error) return <p className="muted">Lädt …</p>

  return (
    <div className="versions-wrap">
      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}
      {revs && revs.length === 0 && <p className="muted">Keine Versionen vorhanden.</p>}
      {revs && revs.length > 0 && (
        <ul className="versions">
          {revs.map((r) => {
            const clientLabel = clientNames ? ((r.client_id && clientNames.get(r.client_id)) || 'unbekannt') : null
            return (
              <li key={r.version}>
                <button
                  type="button"
                  className="link version-toggle"
                  aria-expanded={open === r.version}
                  onClick={() => setOpen(open === r.version ? null : r.version)}
                >
                  <span>
                    v{r.version} · {formatTime(r.ts)}
                    {clientLabel !== null && <span className="muted"> · {clientLabel}</span>}
                  </span>
                </button>
                {r.version !== currentVersion && (
                  <button
                    type="button"
                    className="button small"
                    disabled={restoringRev !== null}
                    onClick={() => restore(r.version)}
                  >
                    {restoringRev === r.version ? 'Wird wiederhergestellt …' : 'Wiederherstellen'}
                  </button>
                )}
                {open === r.version && <div className="preview">{renderPreview(r)}</div>}
              </li>
            )
          })}
        </ul>
      )}
    </div>
  )
}
