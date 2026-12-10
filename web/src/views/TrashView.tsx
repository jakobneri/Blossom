import { useEffect, useState } from 'react'
import { ApiError, api, formatRelativeTime, formatTime, type Note, type NoteSummary } from '../api.ts'
import { useI18n } from '../i18n.tsx'
import { linkProps } from '../router.ts'
import { restoreDeletedNote } from '../trash.ts'

export default function TrashView({ onChanged }: { onChanged: () => void }) {
  const { locale, t } = useI18n()
  const [notes, setNotes] = useState<NoteSummary[] | null>(null)
  const [error, setError] = useState('')
  const [notice, setNotice] = useState<{ text: string; noteId?: string } | null>(null)
  const [restoringId, setRestoringId] = useState<string | null>(null)
  const [reload, setReload] = useState(0)

  useEffect(() => {
    let stale = false
    api
      .notes({ include_deleted: true })
      .then((list) => {
        if (stale) return
        setNotes(
          list
            .filter((n) => n.deleted_at != null)
            .sort((a, b) => (b.deleted_at ?? 0) - (a.deleted_at ?? 0)),
        )
      })
      .catch((e: Error) => {
        if (!stale) setError(e.message)
      })
    return () => {
      stale = true
    }
  }, [reload])

  const restore = async (note: NoteSummary) => {
    if (restoringId) return
    setRestoringId(note.id)
    setError('')
    setNotice(null)
    try {
      const restored: Note = await restoreDeletedNote(note.id, note.version)
      setNotes((cur) => (cur ? cur.filter((x) => x.id !== note.id) : cur))
      onChanged()
      setNotice({
        text: t('trash.restoredNotice', { title: restored.title, path: restored.path }),
        noteId: restored.id,
      })
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        setError(t('trash.conflictError'))
        setReload((r) => r + 1)
      } else {
        setError((e as Error).message)
      }
    } finally {
      setRestoringId(null)
    }
  }

  return (
    <section className="page trash-page">
      <header className="page-head">
        <div>
          <h2>{t('trash.title')}</h2>
          <p className="muted">{t('trash.subtitle')}</p>
        </div>
      </header>
      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}
      {notice && (
        <p className="banner trash-notice" role="status">
          <span>{notice.text}</span>
          {notice.noteId && (
            <a className="button small" {...linkProps({ page: 'note', id: notice.noteId })}>
              {t('common.open')}
            </a>
          )}
        </p>
      )}
      {!notes && !error && <p className="muted">{t('common.loading')}</p>}
      {notes && notes.length === 0 && (
        <div className="empty">
          <p className="muted">{t('trash.empty')}</p>
        </div>
      )}
      {notes && notes.length > 0 && (
        <ul className="trash-list">
          {notes.map((n) => (
            <li key={n.id} className="trash-item">
              <div className="trash-info">
                <strong className="trash-title">{n.title}</strong>
                <div className="trash-meta">
                  <span className="trash-path">{n.path}</span>
                  <small className="muted" title={formatTime(n.deleted_at, locale)}>
                    {t('trash.deletedRel', { rel: formatRelativeTime(n.deleted_at, undefined, locale) })}
                  </small>
                </div>
              </div>
              <button
                className="button small"
                disabled={restoringId === n.id}
                onClick={() => restore(n)}
              >
                {restoringId === n.id ? t('common.restoring') : t('common.restore')}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
