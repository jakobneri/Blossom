import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, formatTime, type FolderEntry, type FolderListing, type NoteSummary } from '../api.ts'
import { FilePlusIcon, FolderIcon, FolderPlusIcon } from '../components/Icons.tsx'
import {
  clearDragState,
  handleFolderDragLeave,
  handleFolderDragOver,
  parseDropItems,
  setDragItems,
} from '../fs/dnd.ts'
import InlineRowInput from '../fs/InlineRowInput.tsx'
import { baseName, itemKey, naturalCompare, type FsItem } from '../fs/types.ts'
import type { EditSource, FsUi } from '../fs/useFsUi.ts'
import { useLongPress } from '../fs/useLongPress.ts'
import { useI18n } from '../i18n.tsx'
import { linkProps, navigate } from '../router.ts'

function useFinePointer(): boolean {
  const [fine, setFine] = useState(() =>
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(pointer: fine)').matches
      : true,
  )
  useEffect(() => {
    if (typeof window.matchMedia !== 'function') return
    const mq = window.matchMedia('(pointer: fine)')
    const onChange = () => setFine(mq.matches)
    mq.addEventListener('change', onChange)
    return () => mq.removeEventListener('change', onChange)
  }, [])
  return fine
}

export default function FolderView({
  path,
  version = 0,
  fsUi,
}: {
  path: string
  version?: number
  fsUi: FsUi
}) {
  const { locale, t } = useI18n()
  const finePointer = useFinePointer()
  const [listing, setListing] = useState<FolderListing | null>(null)
  const [error, setError] = useState('')
  const [fabMenuOpen, setFabMenuOpen] = useState(false)

  useEffect(() => {
    let stale = false
    api
      .folder(path)
      .then((res) => {
        if (!stale) {
          setListing(res)
          setError('')
        }
      })
      .catch((e: Error) => {
        if (!stale) setError(e.message)
      })
    return () => {
      stale = true
    }
  }, [path, version])

  const crumbs = useMemo(() => (path ? path.split('/').filter(Boolean) : []), [path])

  const sortedFolders = useMemo(() => {
    if (!listing) return []
    return [...listing.folders].sort((a, b) => {
      if (path === '') {
        const aName = baseName(a.path)
        const bName = baseName(b.path)
        if (aName === 'Inbox') return -1
        if (bName === 'Inbox') return 1
      }
      return naturalCompare(baseName(a.path), baseName(b.path))
    })
  }, [listing, path])

  const sortedNotes = useMemo(() => {
    if (!listing) return []
    return [...listing.notes].sort((a, b) => naturalCompare(a.title, b.title))
  }, [listing])

  const visibleItems = useMemo<FsItem[]>(() => {
    const out: FsItem[] = []
    for (const f of sortedFolders) {
      out.push({ kind: 'folder', path: f.path, name: baseName(f.path), notesTotal: f.notes_total })
    }
    for (const n of sortedNotes) {
      out.push({ kind: 'note', id: n.id, title: n.title, path: n.path, version: n.version })
    }
    return out
  }, [sortedFolders, sortedNotes])

  const visibleItemsRef = useRef(visibleItems)
  const selectedMapRef = useRef(fsUi.selectedMap)
  const selectionModeRef = useRef(fsUi.selectionMode)

  useEffect(() => {
    visibleItemsRef.current = visibleItems
  }, [visibleItems])

  useEffect(() => {
    selectedMapRef.current = fsUi.selectedMap
  }, [fsUi.selectedMap])

  useEffect(() => {
    selectionModeRef.current = fsUi.selectionMode
  }, [fsUi.selectionMode])

  const {
    toggleSelectItem,
    selectRange,
    setFocusedItem,
    openItemMenu,
    moveItemsTo,
    commitRename,
    stopRename,
    commitCreate,
    stopCreate,
  } = fsUi

  const handleCardOrRowClick = useCallback(
    (e: React.MouseEvent, item: FsItem) => {
      setFocusedItem(item)
      if (e.shiftKey) {
        e.preventDefault()
        selectRange(visibleItemsRef.current, item)
        return
      }
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault()
        toggleSelectItem(item)
        return
      }
      if (selectionModeRef.current) {
        e.preventDefault()
        toggleSelectItem(item)
        return
      }
      if (item.kind === 'folder') {
        navigate({ page: 'folder', path: item.path })
      } else {
        navigate({ page: 'note', id: item.id })
      }
    },
    [selectRange, setFocusedItem, toggleSelectItem],
  )

  const handleDragStart = useCallback((e: React.DragEvent<HTMLElement>, item: FsItem) => {
    const k = itemKey(item)
    const selected = selectedMapRef.current
    const items = selected.has(k) && selected.size > 0 ? [...selected.values()] : [item]
    setDragItems(items)
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('application/x-blossom-fs', JSON.stringify(items))
    e.dataTransfer.setData('text/plain', item.kind === 'folder' ? item.path : item.title)
  }, [])

  const handleDropOnTarget = useCallback(
    (e: React.DragEvent<HTMLElement>, targetFolder: string) => {
      e.preventDefault()
      e.stopPropagation()
      const items = parseDropItems(e)
      clearDragState()
      if (items.length === 0) return
      void moveItemsTo(items, targetFolder).catch(() => undefined)
    },
    [moveItemsTo],
  )

  const draft = fsUi.draftCreate?.source === 'folder' && fsUi.draftCreate.folder === path ? fsUi.draftCreate : null

  return (
    <section
      className="page folder-page"
      onContextMenu={(e) => {
        if (e.target === e.currentTarget) {
          e.preventDefault()
          fsUi.openRootMenu(path, e.clientX, e.clientY, 'folder')
        }
      }}
    >
      <header className="page-head">
        <nav className="crumbs" aria-label="Ordnerpfad">
          <a
            {...linkProps({ page: 'folder', path: '' })}
            className="crumb-drop"
            onDragOver={(e) => handleFolderDragOver(e, '')}
            onDragLeave={handleFolderDragLeave}
            onDrop={(e) => handleDropOnTarget(e, '')}
          >
            {t('nav.allFolders')}
          </a>
          {crumbs.map((c, i) => {
            const target = crumbs.slice(0, i + 1).join('/')
            return (
              <span key={target}>
                {' / '}
                <a
                  {...linkProps({ page: 'folder', path: target })}
                  className="crumb-drop"
                  onDragOver={(e) => handleFolderDragOver(e, target)}
                  onDragLeave={handleFolderDragLeave}
                  onDrop={(e) => handleDropOnTarget(e, target)}
                >
                  {c}
                </a>
              </span>
            )
          })}
        </nav>
        <div className="actions">
          <button
            type="button"
            className={`button${fsUi.selectionMode ? ' primary' : ''}`}
            aria-pressed={fsUi.selectionMode}
            onClick={fsUi.toggleSelectionMode}
          >
            {fsUi.selectionMode ? '✓ Auswahl' : '✓ Auswählen'}
          </button>
          <button
            type="button"
            className="button folder-desktop-action"
            onClick={() => fsUi.startCreate('folder', path, 'folder')}
            data-tip={t('folder.newFolderTip')}
            data-tip-pos="bottom"
          >
            <FolderPlusIcon size={14} />
            <span>{t('folder.newFolder')}</span>
          </button>
          <button
            type="button"
            className="button primary folder-desktop-action write-action"
            onClick={() => fsUi.startCreate('note', path, 'folder')}
            data-tip={t('folder.newNoteTip')}
            data-tip-pos="bottom-end"
          >
            <FilePlusIcon size={14} />
            <span>{t('folder.newNote')}</span>
          </button>
        </div>
      </header>

      {error && <p className="error">{error}</p>}

      {draft?.kind === 'folder' && (
        <div className="folder-inline-create">
          <span className="folder-icon" aria-hidden="true">
            <FolderIcon size={16} />
          </span>
          <InlineRowInput
            initialValue=""
            placeholder="Ordnername …"
            ariaLabel="Neuer Ordner"
            onCommit={(val) => commitCreate('folder', path, val)}
            onCancel={stopCreate}
          />
        </div>
      )}

      {draft?.kind === 'note' && (
        <div className="folder-inline-create">
          <span aria-hidden="true">📄</span>
          <InlineRowInput
            initialValue=""
            placeholder="Notiztitel …"
            ariaLabel="Neue Notiz"
            onCommit={(val) => commitCreate('note', path, val)}
            onCancel={stopCreate}
          />
        </div>
      )}

      {listing && (
        <>
          {sortedFolders.length > 0 && (
            <ul className="cards folders">
              {sortedFolders.map((f) => {
                const k = `folder:${f.path}`
                return (
                  <FolderCard
                    key={f.path}
                    entry={f}
                    countText={t('folder.notesCount', { count: f.notes_total })}
                    selected={fsUi.selectedMap.has(k)}
                    selectionMode={fsUi.selectionMode}
                    editing={fsUi.editing?.source === 'folder' && fsUi.editing.key === k}
                    finePointer={finePointer}
                    onClick={handleCardOrRowClick}
                    onToggleSelect={toggleSelectItem}
                    onOpenMenu={openItemMenu}
                    onDragStart={handleDragStart}
                    onDropFolder={handleDropOnTarget}
                    onCommitRename={commitRename}
                    onCancelRename={stopRename}
                  />
                )
              })}
            </ul>
          )}

          <ul className="list">
            {sortedNotes.map((n) => {
              const k = `note:${n.id}`
              return (
                <FolderNoteRow
                  key={n.id}
                  note={n}
                  timeText={formatTime(n.updated_at, locale)}
                  selected={fsUi.selectedMap.has(k)}
                  selectionMode={fsUi.selectionMode}
                  editing={fsUi.editing?.source === 'folder' && fsUi.editing.key === k}
                  finePointer={finePointer}
                  onClick={handleCardOrRowClick}
                  onToggleSelect={toggleSelectItem}
                  onOpenMenu={openItemMenu}
                  onDragStart={handleDragStart}
                  onCommitRename={commitRename}
                  onCancelRename={stopRename}
                />
              )
            })}
          </ul>

          {sortedNotes.length === 0 && sortedFolders.length === 0 && !draft && (
            <div className="empty">
              <p className="muted">{t('folder.empty')}</p>
              {path && (
                <button
                  type="button"
                  className="button danger"
                  onClick={() => void fsUi.requestDelete([{ kind: 'folder', path, notesTotal: 0 }])}
                >
                  {t('folder.delete')}
                </button>
              )}
            </div>
          )}
        </>
      )}

      {/* Großer „+ Neu“-Knopf unten rechts am Handy */}
      <div className={`folder-fab-wrap${fsUi.selectionMode ? ' above-selection' : ''}`}>
        {fabMenuOpen && (
          <div className="folder-fab-menu" role="menu" aria-label="Neu anlegen">
            <button
              type="button"
              role="menuitem"
              className="fs-menu-item"
              onClick={() => {
                setFabMenuOpen(false)
                fsUi.startCreate('note', path, 'folder')
              }}
            >
              {t('folder.newNote')}
            </button>
            <button
              type="button"
              role="menuitem"
              className="fs-menu-item"
              onClick={() => {
                setFabMenuOpen(false)
                fsUi.startCreate('folder', path, 'folder')
              }}
            >
              {t('folder.newFolder')}
            </button>
          </div>
        )}
        <button
          type="button"
          className="button primary folder-fab"
          aria-expanded={fabMenuOpen}
          onClick={() => setFabMenuOpen((o) => !o)}
        >
          + Neu
        </button>
      </div>
    </section>
  )
}

const FolderCard = memo(function FolderCard({
  entry,
  countText,
  selected,
  selectionMode,
  editing,
  finePointer,
  onClick,
  onToggleSelect,
  onOpenMenu,
  onDragStart,
  onDropFolder,
  onCommitRename,
  onCancelRename,
}: {
  entry: FolderEntry
  countText: string
  selected: boolean
  selectionMode: boolean
  editing: boolean
  finePointer: boolean
  onClick: (e: React.MouseEvent, item: FsItem) => void
  onToggleSelect: (item: FsItem) => void
  onOpenMenu: (item: FsItem, x: number, y: number, source: EditSource) => void
  onDragStart: (e: React.DragEvent<HTMLElement>, item: FsItem) => void
  onDropFolder: (e: React.DragEvent<HTMLElement>, targetFolder: string) => void
  onCommitRename: (item: FsItem, newName: string) => Promise<void>
  onCancelRename: () => void
}) {
  const name = baseName(entry.path)
  const item = useMemo<FsItem>(
    () => ({ kind: 'folder', path: entry.path, name, notesTotal: entry.notes_total }),
    [entry.path, name, entry.notes_total],
  )
  const lp = useLongPress((x, y) => onOpenMenu(item, x, y, 'folder'))

  return (
    <li
      className={`folder-card-item${selected ? ' selected' : ''}`}
      draggable={finePointer && !editing}
      onDragStart={(e) => onDragStart(e, item)}
      onDragEnd={clearDragState}
      onDragOver={(e) => handleFolderDragOver(e, entry.path)}
      onDragLeave={handleFolderDragLeave}
      onDrop={(e) => onDropFolder(e, entry.path)}
      onContextMenu={(e) => {
        e.preventDefault()
        e.stopPropagation()
        onOpenMenu(item, e.clientX, e.clientY, 'folder')
      }}
      onPointerDown={editing ? undefined : lp.onPointerDown}
      onPointerMove={editing ? undefined : lp.onPointerMove}
      onPointerUp={editing ? undefined : lp.onPointerUp}
      onPointerCancel={editing ? undefined : lp.onPointerCancel}
    >
      <div className="folder-card-box">
        {selectionMode && (
          <input
            type="checkbox"
            className="fs-item-check"
            checked={selected}
            aria-label={`${name} auswählen`}
            onClick={(e) => e.stopPropagation()}
            onChange={() => onToggleSelect(item)}
          />
        )}
        {editing ? (
          <div className="folder-card-edit">
            <span className="folder-icon" aria-hidden="true">
              <FolderIcon size={16} />
            </span>
            <InlineRowInput
              initialValue={name}
              ariaLabel="Ordner umbenennen"
              onCommit={(val) => onCommitRename(item, val)}
              onCancel={onCancelRename}
            />
          </div>
        ) : (
          <a
            href={`/f/${entry.path.split('/').map(encodeURIComponent).join('/')}`}
            className="folder-card-link"
            onClick={(e) => {
              if (lp.wasLongPress()) {
                e.preventDefault()
                return
              }
              if (e.button === 0 && !e.altKey) {
                e.preventDefault()
                onClick(e, item)
              }
            }}
          >
            <span className="folder-icon" aria-hidden="true">
              <FolderIcon size={16} />
            </span>
            <strong>{name}</strong>
            <small className="muted">{countText}</small>
          </a>
        )}
        {!editing && (
          <button
            type="button"
            className="row-more"
            aria-label={`Aktionen für ${name}`}
            onClick={(e) => {
              e.preventDefault()
              e.stopPropagation()
              const rect = e.currentTarget.getBoundingClientRect()
              onOpenMenu(item, rect.left, rect.bottom + 4, 'folder')
            }}
          >
            ⋯
          </button>
        )}
      </div>
    </li>
  )
})

const FolderNoteRow = memo(function FolderNoteRow({
  note,
  timeText,
  selected,
  selectionMode,
  editing,
  finePointer,
  onClick,
  onToggleSelect,
  onOpenMenu,
  onDragStart,
  onCommitRename,
  onCancelRename,
}: {
  note: NoteSummary
  timeText: string
  selected: boolean
  selectionMode: boolean
  editing: boolean
  finePointer: boolean
  onClick: (e: React.MouseEvent, item: FsItem) => void
  onToggleSelect: (item: FsItem) => void
  onOpenMenu: (item: FsItem, x: number, y: number, source: EditSource) => void
  onDragStart: (e: React.DragEvent<HTMLElement>, item: FsItem) => void
  onCommitRename: (item: FsItem, newName: string) => Promise<void>
  onCancelRename: () => void
}) {
  const item = useMemo<FsItem>(
    () => ({ kind: 'note', id: note.id, title: note.title, path: note.path, version: note.version }),
    [note.id, note.title, note.path, note.version],
  )
  const lp = useLongPress((x, y) => onOpenMenu(item, x, y, 'folder'))

  return (
    <li
      className={`folder-note-item${selected ? ' selected' : ''}`}
      draggable={finePointer && !editing}
      onDragStart={(e) => onDragStart(e, item)}
      onDragEnd={clearDragState}
      onContextMenu={(e) => {
        e.preventDefault()
        e.stopPropagation()
        onOpenMenu(item, e.clientX, e.clientY, 'folder')
      }}
      onPointerDown={editing ? undefined : lp.onPointerDown}
      onPointerMove={editing ? undefined : lp.onPointerMove}
      onPointerUp={editing ? undefined : lp.onPointerUp}
      onPointerCancel={editing ? undefined : lp.onPointerCancel}
    >
      <div className="folder-note-row">
        {selectionMode && (
          <input
            type="checkbox"
            className="fs-item-check"
            checked={selected}
            aria-label={`${note.title} auswählen`}
            onClick={(e) => e.stopPropagation()}
            onChange={() => onToggleSelect(item)}
          />
        )}
        {editing ? (
          <div className="folder-note-edit">
            <InlineRowInput
              initialValue={note.title}
              ariaLabel="Notiz umbenennen"
              onCommit={(val) => onCommitRename(item, val)}
              onCancel={onCancelRename}
            />
          </div>
        ) : (
          <a
            href={`/n/${encodeURIComponent(note.id)}`}
            onClick={(e) => {
              if (lp.wasLongPress()) {
                e.preventDefault()
                return
              }
              if (e.button === 0 && !e.altKey) {
                e.preventDefault()
                onClick(e, item)
              }
            }}
          >
            <strong>{note.title}</strong>
            <span className="tags">
              {note.tags.map((tag) => (
                <span key={tag} className="tag">
                  #{tag}
                </span>
              ))}
            </span>
            <small className="muted">{timeText}</small>
          </a>
        )}
        {!editing && (
          <button
            type="button"
            className="row-more"
            aria-label={`Aktionen für ${note.title}`}
            onClick={(e) => {
              e.preventDefault()
              e.stopPropagation()
              const rect = e.currentTarget.getBoundingClientRect()
              onOpenMenu(item, rect.left, rect.bottom + 4, 'folder')
            }}
          >
            ⋯
          </button>
        )}
      </div>
    </li>
  )
})
