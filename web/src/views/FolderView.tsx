import { useEffect, useState } from 'react'
import { api, formatTime, type FolderListing } from '../api.ts'
import { linkProps, navigate } from '../router.ts'

export default function FolderView({
  path,
  version = 0,
  onChanged,
}: {
  path: string
  version?: number
  onChanged: () => void
}) {
  const [listing, setListing] = useState<FolderListing | null>(null)
  const [error, setError] = useState('')
  const [reload, setReload] = useState(0)

  useEffect(() => {
    api
      .folder(path)
      .then(setListing)
      .catch((e: Error) => setError(e.message))
  }, [path, reload, version])

  const crumbs = path ? path.split('/') : []

  const newFolder = async () => {
    const name = prompt('Name des neuen Ordners')?.trim()
    if (!name) return
    try {
      await api.createFolder(path ? `${path}/${name}` : name)
      onChanged()
      setReload((r) => r + 1)
    } catch (e) {
      alert((e as Error).message)
    }
  }

  const newNote = async () => {
    const n = await api.createNote({ title: 'Neue Notiz', path: path ? `${path}/` : 'Inbox/' })
    onChanged()
    navigate({ page: 'note', id: n.id })
  }

  const removeFolder = async () => {
    if (!confirm(`Leeren Ordner „${path}“ löschen?`)) return
    try {
      await api.deleteFolder(path)
      onChanged()
      navigate({ page: 'folder', path: crumbs.slice(0, -1).join('/') })
    } catch (e) {
      alert((e as Error).message)
    }
  }

  return (
    <section className="page">
      <header className="page-head">
        <nav className="crumbs">
          <a {...linkProps({ page: 'folder', path: '' })}>Alle Ordner</a>
          {crumbs.map((c, i) => (
            <span key={i}>
              {' / '}
              <a {...linkProps({ page: 'folder', path: crumbs.slice(0, i + 1).join('/') })}>{c}</a>
            </span>
          ))}
        </nav>
        <div className="actions">
          <button className="button" onClick={newFolder}>
            Neuer Ordner
          </button>
          <button className="button primary" onClick={newNote}>
            Neue Notiz
          </button>
        </div>
      </header>
      {error && <p className="error">{error}</p>}
      {listing && (
        <>
          {listing.folders.length > 0 && (
            <ul className="cards folders">
              {listing.folders.map((f) => (
                <li key={f.path}>
                  <a {...linkProps({ page: 'folder', path: f.path })}>
                    <span className="folder-icon">📁</span>
                    <strong>{f.path.split('/').pop()}</strong>
                    <small className="muted">{f.notes_total} Notizen</small>
                  </a>
                </li>
              ))}
            </ul>
          )}
          <ul className="list">
            {listing.notes.map((n) => (
              <li key={n.id}>
                <a {...linkProps({ page: 'note', id: n.id })}>
                  <strong>{n.title}</strong>
                  <span className="tags">
                    {n.tags.map((t) => (
                      <span key={t} className="tag">
                        #{t}
                      </span>
                    ))}
                  </span>
                  <small className="muted">{formatTime(n.updated_at)}</small>
                </a>
              </li>
            ))}
          </ul>
          {listing.notes.length === 0 && listing.folders.length === 0 && (
            <div className="empty">
              <p className="muted">Dieser Ordner ist leer.</p>
              {path && (
                <button className="button danger" onClick={removeFolder}>
                  Ordner löschen
                </button>
              )}
            </div>
          )}
        </>
      )}
    </section>
  )
}
