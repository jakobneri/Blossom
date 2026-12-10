import { useEffect, useMemo, useRef, useState } from 'react'
import { api, type FolderEntry } from '../api.ts'
import { baseName, folderOf, isFolderMoveForbidden, naturalCompare, type FsItem } from './types.ts'

export default function MovePicker(props: {
  open: boolean
  items: readonly FsItem[]
  folders: readonly FolderEntry[]
  onSelect: (targetFolder: string) => Promise<void>
  onCreateFolder: (parentFolder: string, name: string) => Promise<string>
  onClose: () => void
}) {
  if (!props.open || props.items.length === 0) return null
  return <MovePickerDialog {...props} />
}

function MovePickerDialog({
  items,
  folders: initialFolders,
  onSelect,
  onCreateFolder,
  onClose,
}: {
  items: readonly FsItem[]
  folders: readonly FolderEntry[]
  onSelect: (targetFolder: string) => Promise<void>
  onCreateFolder: (parentFolder: string, name: string) => Promise<string>
  onClose: () => void
}) {
  const [folders, setFolders] = useState<readonly FolderEntry[]>(initialFolders)
  const [query, setQuery] = useState('')
  const [picked, setPicked] = useState<string>('')
  const [busy, setBusy] = useState(false)
  const [creating, setCreating] = useState(false)
  const [newName, setNewName] = useState('')
  const [error, setError] = useState('')
  const searchRef = useRef<HTMLInputElement>(null)
  const newInputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    let stale = false
    api
      .folders()
      .then((fresh) => {
        if (!stale) setFolders(fresh)
      })
      .catch(() => undefined)
    requestAnimationFrame(() => searchRef.current?.focus())
    return () => {
      stale = true
    }
  }, [])

  useEffect(() => {
    if (creating) requestAnimationFrame(() => newInputRef.current?.focus())
  }, [creating])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !busy) {
        e.stopPropagation()
        onClose()
      }
    }
    addEventListener('keydown', onKey, true)
    return () => removeEventListener('keydown', onKey, true)
  }, [busy, onClose])

  const movingFolders = useMemo(
    () => items.filter((i): i is Extract<FsItem, { kind: 'folder' }> => i.kind === 'folder').map((f) => f.path),
    [items],
  )

  const isTargetAllowed = (target: string): boolean => {
    for (const f of movingFolders) {
      if (isFolderMoveForbidden(f, target)) return false
    }
    return true
  }

  const allAlreadyIn = (target: string): boolean =>
    items.length > 0 && items.every((i) => folderOf(i.path) === target)

  const sortedFolders = useMemo(() => {
    const entries = folders
      .filter((f) => f.path !== '')
      .slice()
      .sort((a, b) => {
        const aTop = a.path.split('/')[0]
        const bTop = b.path.split('/')[0]
        if (aTop !== bTop) {
          if (aTop === 'Inbox') return -1
          if (bTop === 'Inbox') return 1
        }
        return naturalCompare(a.path, b.path)
      })
    const q = query.trim().toLowerCase()
    if (!q) return entries
    return entries.filter((f) => f.path.toLowerCase().includes(q))
  }, [folders, query])

  const title =
    items.length === 1
      ? `„${items[0].kind === 'folder' ? baseName(items[0].path) : items[0].title}“ verschieben nach…`
      : `${items.length} Elemente verschieben nach…`

  const confirmDisabled = busy || !isTargetAllowed(picked) || allAlreadyIn(picked)

  const submitMove = async (target: string) => {
    if (busy || !isTargetAllowed(target) || allAlreadyIn(target)) return
    setBusy(true)
    setError('')
    try {
      await onSelect(target)
      onClose()
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      setBusy(false)
    }
  }

  const submitNewFolder = async () => {
    const clean = newName.trim()
    if (!clean || busy) return
    setBusy(true)
    setError('')
    try {
      const parent = isTargetAllowed(picked) ? picked : ''
      const createdPath = await onCreateFolder(parent, clean)
      const fresh = await api.folders().catch(() => [...folders, { path: createdPath, notes: 0, notes_total: 0 }])
      setFolders(fresh)
      setPicked(createdPath)
      setCreating(false)
      setNewName('')
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  const rootAllowed = isTargetAllowed('')
  const rootCurrent = allAlreadyIn('')

  return (
    <div
      className="fs-picker-backdrop"
      role="presentation"
      onClick={(e) => {
        if (e.target === e.currentTarget && !busy) onClose()
      }}
    >
      <div className="fs-picker" role="dialog" aria-modal="true" aria-labelledby="fs-picker-title">
        <div className="fs-picker-head">
          <h3 id="fs-picker-title">{title}</h3>
          <button type="button" className="icon" onClick={onClose} disabled={busy} aria-label="Schließen">
            ×
          </button>
        </div>
        <div className="fs-picker-search">
          <input
            ref={searchRef}
            type="search"
            placeholder="Ordner suchen …"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            aria-label="Ordner durchsuchen"
          />
        </div>
        {error && (
          <p className="banner warn fs-picker-error" role="alert">
            {error}
          </p>
        )}
        <ul className="fs-picker-list" role="listbox" aria-label="Zielordner">
          {(!query.trim() || 'alle ordner wurzel'.includes(query.trim().toLowerCase())) && (
            <li>
              <button
                type="button"
                role="option"
                aria-selected={picked === ''}
                aria-disabled={!rootAllowed}
                disabled={!rootAllowed}
                className={`fs-picker-row${picked === '' ? ' selected' : ''}${rootCurrent ? ' current' : ''}`}
                onClick={() => setPicked('')}
                onDoubleClick={() => void submitMove('')}
              >
                <span className="fs-picker-icon" aria-hidden="true">
                  ⌂
                </span>
                <span className="fs-picker-name">Alle Ordner (Wurzel)</span>
                {rootCurrent && <small className="muted">(aktuell)</small>}
              </button>
            </li>
          )}
          {sortedFolders.map((f) => {
            const depth = f.path.split('/').length
            const allowed = isTargetAllowed(f.path)
            const current = allAlreadyIn(f.path)
            return (
              <li key={f.path}>
                <button
                  type="button"
                  role="option"
                  aria-selected={picked === f.path}
                  aria-disabled={!allowed}
                  disabled={!allowed}
                  className={`fs-picker-row${picked === f.path ? ' selected' : ''}${current ? ' current' : ''}`}
                  style={{ paddingLeft: `${0.75 + depth * 1}rem` }}
                  onClick={() => setPicked(f.path)}
                  onDoubleClick={() => void submitMove(f.path)}
                >
                  <span className="fs-picker-icon" aria-hidden="true">
                    📁
                  </span>
                  <span className="fs-picker-name">{baseName(f.path)}</span>
                  <small className="muted fs-picker-path">
                    {current ? '(aktuell)' : !allowed ? '(nicht möglich)' : f.notes_total || ''}
                  </small>
                </button>
              </li>
            )
          })}
          {sortedFolders.length === 0 && query.trim() && (
            <li className="muted fs-picker-empty">Keine passenden Ordner gefunden.</li>
          )}
        </ul>
        <div className="fs-picker-new">
          {creating ? (
            <div className="fs-picker-new-form">
              <input
                ref={newInputRef}
                type="text"
                placeholder={`Neuer Ordner in „${picked || 'Wurzel'}“ …`}
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault()
                    void submitNewFolder()
                  } else if (e.key === 'Escape') {
                    e.preventDefault()
                    setCreating(false)
                    setNewName('')
                  }
                }}
                aria-label="Name des neuen Ordners"
                disabled={busy}
              />
              <button
                type="button"
                className="button small primary"
                disabled={busy || !newName.trim()}
                onClick={() => void submitNewFolder()}
              >
                Anlegen
              </button>
              <button
                type="button"
                className="button small"
                disabled={busy}
                onClick={() => {
                  setCreating(false)
                  setNewName('')
                }}
              >
                Abbrechen
              </button>
            </div>
          ) : (
            <button
              type="button"
              className="button ghost fs-picker-new-btn"
              disabled={busy || !isTargetAllowed(picked)}
              onClick={() => setCreating(true)}
            >
              + Neuer Ordner hier{picked ? ` (${baseName(picked)})` : ''}
            </button>
          )}
        </div>
        <div className="fs-picker-footer">
          <button type="button" className="button" disabled={busy} onClick={onClose}>
            Abbrechen
          </button>
          <button
            type="button"
            className="button primary"
            disabled={confirmDisabled}
            onClick={() => void submitMove(picked)}
          >
            {busy ? 'Verschiebt …' : `Nach „${picked ? baseName(picked) : 'Alle Ordner'}“ verschieben`}
          </button>
        </div>
      </div>
    </div>
  )
}
