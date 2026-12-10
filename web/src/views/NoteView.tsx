import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { ApiError, api, formatTime, type Note } from '../api.ts'
import { FolderIcon, PanelRightCloseIcon, PanelRightOpenIcon } from '../components/Icons.tsx'
import { diffLines, diffMeta, groupDiffBlocks } from '../diff.ts'
import type { FormatCommand } from '../editor/commands.ts'
import type { EditorHandle } from '../editor/Editor.tsx'
import MarkdownPreview from '../editor/MarkdownPreview.tsx'
import EditorToolbar from '../editor/Toolbar.tsx'
import { duplicateNote } from '../fs/actions.ts'
import type { FsUi } from '../fs/useFsUi.ts'
import { useI18n } from '../i18n.tsx'
import { navigate } from '../router.ts'
import { useSettings } from '../settings.tsx'
import NoteDetails, { type Apply } from './NoteDetails.tsx'

const Editor = lazy(() => import('../editor/Editor.tsx'))

type Patch = { body_md?: string; path?: string; tags?: string[] }
const parseTags = (raw: string) =>
  raw
    .split(/[,\s]+/)
    .map((x) => x.replace(/^#/, '').trim())
    .filter(Boolean)

type Status = 'saved' | 'dirty' | 'saving' | 'conflict' | 'error'

export default function NoteView({
  id,
  treeVersion = 0,
  fsUi,
  onChanged,
  onDeleted,
}: {
  id: string
  treeVersion?: number
  fsUi?: FsUi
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
        setLoadError('')
        setGeneration((g) => g + 1)
      })
      .catch((e: Error) =>
        setLoadError(e instanceof ApiError && e.status === 404 ? t('note.notFound') : e.message),
      )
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
      treeVersion={treeVersion}
      fsUi={fsUi}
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
  treeVersion,
  fsUi,
  onReload,
  onRestoreConflict,
  restoreConflict,
  onChanged,
  onDeleted,
}: {
  note: Note
  treeVersion: number
  fsUi?: FsUi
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
  const [bodyDraft, setBodyDraft] = useState(initial.body_md)
  const [status, setStatus] = useState<Status>('saved')
  const [message, setMessage] = useState('')
  const [showDetails, setShowDetails] = useState(true)
  const [preview, setPreview] = useState(false)
  const [conflictServer, setConflictServer] = useState<Note | null>(null)
  const [showConflictDiff, setShowConflictDiff] = useState(false)

  const editor = useRef<EditorHandle | null>(null)
  const titleInputRef = useRef<HTMLInputElement | null>(null)
  const focusEditorOnReady = useRef(false)

  // Änderungen sammeln und nacheinander senden, immer mit der aktuellen Version.
  const pending = useRef<Patch>({})
  const pendingTitle = useRef<string | null>(null)
  const version = useRef(initial.version)
  const latestNote = useRef(initial)
  const chain = useRef<Promise<void>>(Promise.resolve())
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const titleTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const overrideVersion = useRef<number | 'force' | null>(null)

  const hasPending = () =>
    pendingTitle.current !== null || Object.keys(pending.current).length > 0

  const flush = useCallback(() => {
    clearTimeout(timer.current)
    clearTimeout(titleTimer.current)
    chain.current = chain.current.then(async () => {
      const nextTitle = pendingTitle.current
      const patch = pending.current
      if (nextTitle === null && Object.keys(patch).length === 0) return

      pendingTitle.current = null
      pending.current = {}
      setStatus('saving')

      try {
        const takeVersion = () => {
          const ov = overrideVersion.current
          overrideVersion.current = null
          if (ov === 'force') return undefined
          if (typeof ov === 'number') return ov
          return version.current
        }

        if (nextTitle !== null) {
          const clean = nextTitle.trim()
          if (clean && clean !== latestNote.current.title) {
            const renamed = await api.renameNote(initial.id, clean, takeVersion())
            version.current = renamed.version
            latestNote.current = renamed
            setNote(renamed)
            setTitle(renamed.title)
            setPath(renamed.path)
            onChanged()
          }
        }

        if (Object.keys(patch).length > 0) {
          const saved = await api.updateNote(initial.id, {
            ...patch,
            version: takeVersion(),
          })
          version.current = saved.version
          latestNote.current = saved
          setNote(saved)
          setPath(saved.path)
          if (patch.path !== undefined || patch.tags !== undefined) onChanged()
        }

        setConflictServer(null)
        setShowConflictDiff(false)
        setStatus(hasPending() ? 'dirty' : 'saved')
      } catch (e) {
        if (nextTitle !== null && pendingTitle.current === null) pendingTitle.current = nextTitle
        pending.current = { ...patch, ...pending.current }
        if (e instanceof ApiError && e.status === 409) {
          setStatus('conflict')
          api
            .note(initial.id)
            .then((fresh) => setConflictServer(fresh))
            .catch(() => {
              if (e.currentVersion) {
                setConflictServer({ ...latestNote.current, version: e.currentVersion })
              }
            })
        } else {
          setStatus('error')
          setMessage((e as Error).message)
        }
      }
    })
    return chain.current
  }, [initial.id, onChanged])

  const queuePatch = useCallback(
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

  const queueTitleRename = useCallback(
    (newTitle: string, delay = 1000) => {
      pendingTitle.current = newTitle
      setStatus((s) => (s === 'conflict' ? s : 'dirty'))
      clearTimeout(titleTimer.current)
      titleTimer.current = setTimeout(() => {
        void flush()
      }, delay)
    },
    [flush],
  )

  // Metadaten nach Verschieben/Umbenennen im Baum synchronisieren, sofern keine ungespeicherten Änderungen offen sind.
  useEffect(() => {
    if (treeVersion === 0) return
    if (hasPending()) return
    let stale = false
    api
      .note(initial.id)
      .then((fresh) => {
        if (stale || hasPending()) return
        version.current = fresh.version
        latestNote.current = fresh
        setNote(fresh)
        setTitle(fresh.title)
        setPath(fresh.path)
        setTags(fresh.tags.join(', '))
      })
      .catch(() => undefined)
    return () => {
      stale = true
    }
  }, [treeVersion, initial.id])

  // Beim Verlassen ungespeicherte Änderungen senden bzw. warnen.
  useEffect(() => {
    const warn = (e: BeforeUnloadEvent) => {
      if (hasPending()) e.preventDefault()
    }
    addEventListener('beforeunload', warn)
    return () => {
      removeEventListener('beforeunload', warn)
      void flush()
    }
  }, [flush])

  // Globale Editor-Shortcuts: Strg+S (Speichern), Strg+E (Schreiben/Vorschau).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = (e.ctrlKey || e.metaKey) && !e.altKey
      if (!mod) return
      const key = e.key.toLowerCase()
      if (key === 's') {
        e.preventDefault()
        void flush()
      } else if (key === 'e') {
        e.preventDefault()
        setPreview((p) => !p)
      }
    }
    addEventListener('keydown', onKey)
    return () => removeEventListener('keydown', onKey)
  }, [flush])

  const onBody = useCallback(
    (body_md: string) => {
      setBodyDraft(body_md)
      queuePatch({ body_md })
    },
    [queuePatch],
  )

  const commitTitle = () => {
    const clean = title.trim()
    if (!clean) {
      pendingTitle.current = null
      clearTimeout(titleTimer.current)
      setTitle(latestNote.current.title)
      return
    }
    if (clean !== latestNote.current.title || pendingTitle.current !== null) {
      queueTitleRename(clean, 0)
    }
  }

  const commitTags = () => {
    const list = parseTags(tags)
    if (list.join(',') !== note.tags.join(',')) queuePatch({ tags: list }, 0)
  }

  const commitPath = () => {
    const p = path.trim()
    if (p && p !== note.path) queuePatch({ path: p }, 0)
    else setPath(note.path)
  }

  // Vorschläge aus der Seitenleiste übernehmen.
  const apply: Apply = {
    tag: (tag) => {
      const list = parseTags(tags)
      if (list.includes(tag)) return
      list.push(tag)
      setTags(list.join(', '))
      queuePatch({ tags: list }, 0)
    },
    folder: (folder) => {
      const name = note.path.split('/').pop() ?? note.path
      const p = folder ? `${folder}/${name}` : name
      setPath(p)
      queuePatch({ path: p }, 0)
    },
    link: (linkTitle) => editor.current?.appendLine(`[[${linkTitle}]]`),
  }

  const remove = async () => {
    await flush()
    if (hasPending()) return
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

  const keepMine = async () => {
    let targetVersion: number | undefined = conflictServer?.version
    if (targetVersion === undefined) {
      try {
        const fresh = await api.note(note.id)
        targetVersion = fresh.version
        setConflictServer(fresh)
      } catch {
        // Fallback ohne Version
      }
    }
    overrideVersion.current = targetVersion ?? 'force'
    void flush()
  }

  const openMovePicker = async () => {
    await flush()
    fsUi?.openMovePicker([
      {
        kind: 'note',
        id: note.id,
        title: note.title,
        path: note.path,
        version: version.current,
      },
    ])
  }

  const openNoteMenu = (e: React.MouseEvent<HTMLButtonElement>) => {
    const rect = e.currentTarget.getBoundingClientRect()
    if (!fsUi) {
      void remove()
      return
    }
    fsUi.openCustomMenu({
      title: note.title,
      x: rect.left,
      y: rect.bottom + 4,
      entries: [
        {
          id: 'rename',
          label: 'Umbenennen',
          onSelect: () => {
            titleInputRef.current?.focus()
            titleInputRef.current?.select()
          },
        },
        {
          id: 'move',
          label: 'Verschieben nach…',
          onSelect: () => void openMovePicker(),
        },
        {
          id: 'duplicate',
          label: 'Duplizieren',
          onSelect: () => {
            void flush()
              .then(() => duplicateNote(fsUi.actionCtx, note.id))
              .then((copy) => navigate({ page: 'note', id: copy.id }))
              .catch(() => undefined)
          },
        },
        {
          id: 'details',
          label: showDetails ? 'Details ausblenden' : 'Details einblenden',
          onSelect: () => setShowDetails((s) => !s),
        },
        ...(!deleted
          ? [
              {
                id: 'delete',
                label: 'Löschen',
                danger: true,
                onSelect: () => void remove(),
              },
            ]
          : []),
      ],
    })
  }

  const handleWikilink = async (target: string) => {
    const clean = target.trim().toLowerCase()
    if (!clean) return
    try {
      const hits = await api.search(target, 'notes', 15)
      const exact =
        hits.find((h) => (h.path ?? '').replace(/\.md$/, '').toLowerCase() === clean) ??
        hits.find((h) => h.title.toLowerCase() === clean) ??
        hits[0]
      if (exact) {
        navigate({ page: 'note', id: exact.id })
        return
      }
      const list = await api.notes({ limit: 500 })
      const fromList =
        list.find((n) => n.path.replace(/\.md$/, '').toLowerCase() === clean) ??
        list.find((n) => n.title.toLowerCase() === clean)
      if (fromList) {
        navigate({ page: 'note', id: fromList.id })
        return
      }
      fsUi?.actionCtx.pushToast({
        text: `Notiz „${target}“ nicht gefunden.`,
        tone: 'warn',
        durationMs: 4000,
      })
    } catch {
      fsUi?.actionCtx.pushToast({
        text: `Link „${target}“ konnte nicht geöffnet werden.`,
        tone: 'error',
        durationMs: 4000,
      })
    }
  }

  const handleToggleTaskLine = (lineIndex: number) => {
    if (deleted) return
    const lines = bodyDraft.replace(/\r\n?/g, '\n').split('\n')
    const line = lines[lineIndex]
    if (!line) return
    const nextLine = line.replace(/^(\s*[-*+]\s+\[)([ xX])(\]\s*)/, (_, a: string, mark: string, b: string) => {
      return `${a}${mark === ' ' ? 'x' : ' '}${b}`
    })
    if (nextLine === line) return
    lines[lineIndex] = nextLine
    const nextBody = lines.join('\n')
    setBodyDraft(nextBody)
    queuePatch({ body_md: nextBody }, 0)
  }

  const conflictDiff = useMemo(() => {
    if (status !== 'conflict' || !conflictServer || !showConflictDiff) return null
    const meta = diffMeta(
      [{ label: 'Titel', value: conflictServer.title }],
      [{ label: 'Titel', value: title }],
    )
    const blocks = groupDiffBlocks(diffLines(conflictServer.body_md, bodyDraft))
    return { meta, blocks }
  }, [status, conflictServer, showConflictDiff, title, bodyDraft])

  const folder = folderOf(note.path)
  const deleted = !!note.deleted_at
  const folderParts = folder.split('/').filter(Boolean)

  return (
    <div className={`note-layout${showDetails ? '' : ' no-details'}`}>
      <section className="note">
        <header className="note-head">
          <nav className="crumbs note-crumbs" aria-label="Ordnerpfad">
            <button
              type="button"
              className="note-folder-crumb"
              disabled={deleted || !fsUi}
              onClick={() => void openMovePicker()}
              title="Ordner wechseln (Verschieben nach…)"
            >
              <FolderIcon size={14} />
              <span>{folderParts.length > 0 ? folderParts.join(' / ') : t('nav.allFolders')}</span>
            </button>
          </nav>
          <div className="actions">
            <SaveState status={status} />
            <div className="note-mode-tabs" role="tablist" aria-label="Editor-Ansicht">
              <button
                type="button"
                role="tab"
                aria-selected={!preview}
                className={!preview ? 'active' : ''}
                onClick={() => setPreview(false)}
              >
                Schreiben
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={preview}
                className={preview ? 'active' : ''}
                onClick={() => setPreview(true)}
                title="Vorschau (Strg+E)"
              >
                Vorschau
              </button>
            </div>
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
            <button
              type="button"
              className="icon-btn small ghost note-more-btn"
              onClick={openNoteMenu}
              aria-label="Aktionen für Notiz"
              title="Weitere Aktionen"
            >
              ⋯
            </button>
          </div>
        </header>

        {deleted && <p className="banner">{t('note.deletedBanner')}</p>}
        {status === 'conflict' && (
          <div className="banner warn note-conflict-banner">
            <div className="note-conflict-row">
              <span>{t('note.conflictInline')}</span>
              <div className="actions">
                <button type="button" className="button small danger" onClick={() => void keepMine()}>
                  Meine Version behalten
                </button>
                <button type="button" className="button small" onClick={onReload}>
                  Neu laden
                </button>
                {conflictServer && (
                  <button
                    type="button"
                    className="button small ghost"
                    onClick={() => setShowConflictDiff((d) => !d)}
                  >
                    {showConflictDiff ? 'Diff ausblenden' : 'Diff anzeigen'}
                  </button>
                )}
              </div>
            </div>
            {conflictDiff && (
              <div className="diff-view note-conflict-diff">
                {conflictDiff.meta.map((line, i) => (
                  <div key={`m-${i}`} className={`diff-line diff-line-${line.kind}`}>
                    <span className="diff-sigil">{line.kind === 'add' ? '+' : '−'}</span>
                    <span className="diff-text">{line.text}</span>
                  </div>
                ))}
                {conflictDiff.blocks.map((block) =>
                  block.type === 'line' ? (
                    <div key={`l-${block.index}`} className={`diff-line diff-line-${block.line.kind}`}>
                      <span className="diff-sigil">
                        {block.line.kind === 'add' ? '+' : block.line.kind === 'remove' ? '−' : ' '}
                      </span>
                      <span className="diff-text">{block.line.text || '\u00a0'}</span>
                    </div>
                  ) : (
                    <div key={`c-${block.startIndex}`} className="muted diff-empty">
                      … {block.lines.length} unveränderte Zeilen
                    </div>
                  ),
                )}
              </div>
            )}
          </div>
        )}
        {status === 'error' && <p className="banner warn">{t('note.saveFailed', { message })}</p>}

        <input
          ref={titleInputRef}
          className="title-input"
          value={title}
          disabled={deleted}
          onChange={(e) => {
            const val = e.target.value
            setTitle(val)
            queueTitleRename(val, 1000)
          }}
          onBlur={commitTitle}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault()
              commitTitle()
              if (preview) {
                focusEditorOnReady.current = true
                setPreview(false)
              } else if (editor.current) {
                requestAnimationFrame(() => editor.current?.focus())
              } else {
                focusEditorOnReady.current = true
              }
            }
          }}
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

        <div className="note-body-wrap">
          {preview ? (
            <MarkdownPreview
              markdown={bodyDraft}
              onWikilink={(target) => void handleWikilink(target)}
              onToggleTask={deleted ? undefined : handleToggleTaskLine}
            />
          ) : (
            <Suspense fallback={<p className="muted">{t('note.editorLoading')}</p>}>
              <Editor
                initial={bodyDraft}
                onChange={onBody}
                readOnly={deleted}
                handleRef={editor}
                onReady={() => {
                  if (focusEditorOnReady.current) {
                    focusEditorOnReady.current = false
                    requestAnimationFrame(() => editor.current?.focus())
                  }
                }}
              />
            </Suspense>
          )}
        </div>

        {!deleted && (
          <EditorToolbar
            preview={preview}
            disabled={deleted}
            onCommand={(cmd: FormatCommand) => {
              editor.current?.runCommand(cmd)
            }}
            onTogglePreview={() => setPreview((p) => !p)}
          />
        )}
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
