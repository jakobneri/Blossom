import { useEffect, useState } from 'react'
import { api, formatTime, type FolderListing } from '../api.ts'
import { FilePlusIcon, FolderIcon, FolderPlusIcon } from '../components/Icons.tsx'
import { useI18n } from '../i18n.tsx'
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
  const { locale, t } = useI18n()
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
    const name = prompt(t('folder.promptName'))?.trim()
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
    const n = await api.createNote({ title: t('common.newNoteTitle'), path: path ? `${path}/` : 'Inbox/' })
    onChanged()
    navigate({ page: 'note', id: n.id })
  }

  const removeFolder = async () => {
    if (!confirm(t('folder.confirmDelete', { path }))) return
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
          <a {...linkProps({ page: 'folder', path: '' })}>{t('nav.allFolders')}</a>
          {crumbs.map((c, i) => (
            <span key={i}>
              {' / '}
              <a {...linkProps({ page: 'folder', path: crumbs.slice(0, i + 1).join('/') })}>{c}</a>
            </span>
          ))}
        </nav>
        <div className="actions">
          <button
            className="button"
            onClick={newFolder}
            data-tip={t('folder.newFolderTip')}
            data-tip-pos="bottom"
          >
            <FolderPlusIcon size={14} />
            <span>{t('folder.newFolder')}</span>
          </button>
          <button
            className="button primary"
            onClick={newNote}
            data-tip={t('folder.newNoteTip')}
            data-tip-pos="bottom-end"
          >
            <FilePlusIcon size={14} />
            <span>{t('folder.newNote')}</span>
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
                    <span className="folder-icon"><FolderIcon size={16} /></span>
                    <strong>{f.path.split('/').pop()}</strong>
                    <small className="muted">{t('folder.notesCount', { count: f.notes_total })}</small>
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
                    {n.tags.map((tag) => (
                      <span key={tag} className="tag">
                        #{tag}
                      </span>
                    ))}
                  </span>
                  <small className="muted">{formatTime(n.updated_at, locale)}</small>
                </a>
              </li>
            ))}
          </ul>
          {listing.notes.length === 0 && listing.folders.length === 0 && (
            <div className="empty">
              <p className="muted">{t('folder.empty')}</p>
              {path && (
                <button className="button danger" onClick={removeFolder}>
                  {t('folder.delete')}
                </button>
              )}
            </div>
          )}
        </>
      )}
    </section>
  )
}
