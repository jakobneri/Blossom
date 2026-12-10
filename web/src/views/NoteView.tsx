import { Suspense, lazy, useCallback, useEffect, useRef, useState } from 'react'
import { ApiError, api, formatTime, type Note } from '../api.ts'
import { linkProps, navigate } from '../router.ts'
import NoteDetails, { type Apply } from './NoteDetails.tsx'
import { PanelRightCloseIcon, PanelRightOpenIcon, TrashIcon } from '../components/Icons.tsx'
import type { EditorHandle } from '../editor/Editor.tsx'
import { useI18n } from '../i18n.tsx'
import { useSettings } from '../settings.tsx'

const Editor = lazy(() => import('../editor/Editor.tsx'))

type Patch = { title?: string; body_md?: string; path?: string; tags?: string[] }
const parseTags = (raw: string) =>
  raw
    .split(/[,\s]+/)
    .map((x) => x.replace(/^#/, '').trim())
    .filter(Boolean)

type Status = 'saved' | 'dirty' | 'saving' | 'conflict' | 'error'

export default function NoteView({
  id,
  onChanged,
  onDeleted,
}: {
  id: string
  onChanged: () => void
  onDeleted?: (note: Note) => void
}) {
  const { t } = useI18n()
  const [note, setNote] = useState<Note | null>(null)
  const [loadError, setLoadError] = useState('')
  const [restoreConflict, setRestoreConflict] = useState('')
  // Bei Neuladen nach Konflikt oder Wiederherstellen den Editor neu aufbauen.
  const [generation, setGeneration] = useState(0)

  const load = useCallback(() => {
    api
      .note(id)
      .then((n) => {
        setNote(n)
        setGeneration((g) => g + 1)
      })
      .catch((e: Error) => setLoadError(e instanceof ApiError && e.status === 404 ? t('note.notFound') : e.message))
  }, [id, t])
  useEffect(load, [load])

  const reloadFresh = useCallback(() => {
    setRestoreConflict('')
    load()
  }, [load])

  const handleRestoreConflict = useCallback(() => {
    setRestoreConflict(t('note.conflictReloaded'))
    load()
  }, [load, t])

  if (loadError) return <p className="error pad">{loadError}</p>
  if (!note) return <p className="muted pad">{t('common.loading')}</p>
  return (
    <NoteEditor
      key={generation}
      note={note}
      onReload={reloadFresh}
      onRestoreConflict={handleRestoreConflict}
      restoreConflict={restoreConflict}
      onChanged={onChanged}
      onDeleted={onDeleted}
    />
  )
}

function NoteEditor({
  note: initial,
  onReload,
  onRestoreConflict,
  restoreConflict,
  onChanged,
  onDeleted,
}: {
  note: Note
  onReload: () => void
  onRestoreConflict: () => void
  restoreConflict: string
  onChanged: () => void
  onDeleted?: (note: Note) => void
}) {
  const { values } = useSettings()
  const { locale, t } = useI18n()
  const [note, setNote] = useState(initial)
  const [title, setTitle] = useState(initial.title)
  const [tags, setTags] = useState(initial.tags.join(', '))
  const [path, setPath] = useState(initial.path)
  const [status, setStatus] = useState<Status>('saved')
  const [message, setMessage] = useState('')
  const [showDetails, setShowDetails] = useState(true)
  const editor = useRef<EditorHandle | null>(null)

  // Änderungen sammeln und nacheinander senden, immer mit der aktuellen Version.
  const pending = useRef<Patch>({})
  const version = useRef(initial.version)
  const chain = useRef<Promise<void>>(Promise.resolve())
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const force = useRef(false)

  const flush = useCallback(() => {
    clearTimeout(timer.current)
    chain.current = chain.current.then(async () => {
      const patch = pending.current
      if (Object.keys(patch).length === 0) return
      pending.current = {}
      setStatus('saving')
      try {
        const saved = await api.updateNote(initial.id, {
          ...patch,
          version: force.current ? undefined : version.current,
        })
        force.current = false
        version.current = saved.version
        setNote(saved)
        setPath(saved.path)
        setStatus(Object.keys(pending.current).length ? 'dirty' : 'saved')
        if (patch.path !== undefined || patch.title !== undefined || patch.tags !== undefined) onChanged()
      } catch (e) {
        // Nicht verlieren: zurück in die Warteschlange, neuere Werte gewinnen.
        pending.current = { ...patch, ...pending.current }
        if (e instanceof ApiError && e.status === 409) {
          setStatus('conflict')
        } else {
          setStatus('error')
          setMessage((e as Error).message)
        }
      }
    })
    return chain.current
  }, [initial.id, onChanged])

  const queue = useCallback(
    (patch: Patch, delay = values.editor.autosave_ms) => {
      pending.current = { ...pending.current, ...patch }
      setStatus((s) => (s === 'conflict' ? s : 'dirty'))
      clearTimeout(timer.current)
      timer.current = setTimeout(() => {
        void flush()
      }, delay)
    },
    [flush, values.editor.autosave_ms],
  )

  // Beim Verlassen ungespeicherte Änderungen senden bzw. warnen.
  useEffect(() => {
    const warn = (e: BeforeUnloadEvent) => {
      if (Object.keys(pending.current).length) e.preventDefault()
    }
    addEventListener('beforeunload', warn)
    return () => {
      removeEventListener('beforeunload', warn)
      void flush()
    }
  }, [flush])

  const onBody = useCallback((body_md: string) => queue({ body_md }), [queue])

  const commitTitle = () => {
    const t = title.trim()
    if (t && t !== note.title) queue({ title: t }, 0)
    else setTitle(note.title)
  }
  const commitTags = () => {
    const list = parseTags(tags)
    if (list.join(',') !== note.tags.join(',')) queue({ tags: list }, 0)
  }
  const commitPath = () => {
    const p = path.trim()
    if (p && p !== note.path) queue({ path: p }, 0)
    else setPath(note.path)
  }

  // Vorschläge aus der Seitenleiste übernehmen.
  const apply: Apply = {
    tag: (tag) => {
      const list = parseTags(tags)
      if (list.includes(tag)) return
      list.push(tag)
      setTags(list.join(', '))
      queue({ tags: list }, 0)
    },
    folder: (folder) => {
      const name = note.path.split('/').pop() ?? note.path
      const p = folder ? `${folder}/${name}` : name
      setPath(p)
      queue({ path: p }, 0)
    },
    link: (title) => editor.current?.appendLine(`[[${title}]]`),
  }

  const remove = async () => {
    await flush()
    if (Object.keys(pending.current).length > 0) return
    try {
      const deletedNote = await api.deleteNote(note.id, version.current)
      onChanged()
      onDeleted?.(deletedNote)
      navigate({ page: 'folder', path: folderOf(note.path) })
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        setStatus('conflict')
      } else {
        setStatus('error')
        setMessage((e as Error).message)
      }
    }
  }

  const overwrite = () => {
    force.current = true
    void flush()
  }

  const folder = folderOf(note.path)
  const deleted = !!note.deleted_at

  return (
    <div className={`note-layout${showDetails ? '' : ' no-details'}`}>
      <section className="note">
        <header className="note-head">
          <nav className="crumbs">
            <a {...linkProps({ page: 'folder', path: '' })}>{t('nav.allFolders')}</a>
            {folder
              .split('/')
              .filter(Boolean)
              .map((c, i, all) => (
                <span key={i}>
                  {' / '}
                  <a {...linkProps({ page: 'folder', path: all.slice(0, i + 1).join('/') })}>{c}</a>
                </span>
              ))}
          </nav>
          <div className="actions">
            <SaveState status={status} />
            <button
              type="button"
              className={`icon-btn small ghost${showDetails ? ' active' : ''}`}
              onClick={() => setShowDetails((s) => !s)}
              aria-label={showDetails ? t('note.detailsHideTip') : t('note.detailsShowTip')}
              aria-pressed={showDetails}
              data-tip={showDetails ? t('note.detailsHideTip') : t('note.detailsShowTip')}
              data-tip-pos="bottom"
            >
              {showDetails ? <PanelRightCloseIcon size={15} /> : <PanelRightOpenIcon size={15} />}
            </button>
            {!deleted && (
              <button
                type="button"
                className="icon-btn small danger ghost"
                onClick={remove}
                aria-label={t('common.delete')}
                data-tip={t('note.trashTip')}
                data-tip-pos="bottom-end"
              >
                <TrashIcon size={15} />
              </button>
            )}
          </div>
        </header>
        {deleted && <p className="banner">{t('note.deletedBanner')}</p>}
        {status === 'conflict' && (
          <div className="banner warn">
            {t('note.conflictInline')}
            <button className="button" onClick={onReload}>
              {t('note.conflictReload')}
            </button>
            <button className="button danger" onClick={overwrite}>
              {t('note.conflictOverwrite')}
            </button>
          </div>
        )}
        {status === 'error' && <p className="banner warn">{t('note.saveFailed', { message })}</p>}
        <input
          className="title-input"
          value={title}
          disabled={deleted}
          onChange={(e) => setTitle(e.target.value)}
          onBlur={commitTitle}
          onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()}
          aria-label={t('note.titleLabel')}
        />
        <div className="meta-row">
          <label>
            {t('details.metaPath')}
            <input
              value={path}
              disabled={deleted}
              onChange={(e) => setPath(e.target.value)}
              onBlur={commitPath}
              onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()}
            />
          </label>
          <label>
            {t('note.tagsLabel')}
            <input
              value={tags}
              disabled={deleted}
              placeholder={t('note.tagsSamplePlaceholder')}
              onChange={(e) => setTags(e.target.value)}
              onBlur={commitTags}
              onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()}
            />
          </label>
          <small className="muted">
            {note.source !== 'web' && <>{t('note.sourceMeta', { source: note.source })}</>}
            {t('note.updatedShort', { time: formatTime(note.updated_at, locale), version: note.version })}
          </small>
        </div>
        <Suspense fallback={<p className="muted">{t('note.editorLoading')}</p>}>
          <Editor initial={initial.body_md} onChange={onBody} readOnly={deleted} handleRef={editor} />
        </Suspense>
      </section>
      {showDetails && (
        <NoteDetails
          note={note}
          onRestored={() => {
            onReload()
            onChanged()
          }}
          onConflict={onRestoreConflict}
          initialTab={restoreConflict ? 'versions' : 'links'}
          initialRestoreError={restoreConflict}
          apply={deleted ? undefined : apply}
        />
      )}
    </div>
  )
}

function SaveState({ status }: { status: Status }) {
  const { t } = useI18n()
  const text = {
    saved: t('note.statusSaved'),
    dirty: t('note.statusDirty'),
    saving: t('note.statusSaving'),
    conflict: t('note.statusConflictShort'),
    error: t('note.statusErrorShort'),
  }[status]
  return <span className={`save-state ${status}`}>{text}</span>
}

function folderOf(path: string) {
  const i = path.lastIndexOf('/')
  return i < 0 ? '' : path.slice(0, i)
}
