import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, type FolderEntry, type NoteSummary } from '../api.ts'
import { navigate, type Route } from '../router.ts'
import { useLongPress } from './useLongPress.ts'
import {
  clearDragState,
  handleFolderDragLeave,
  handleFolderDragOver,
  parseDropItems,
  setDragItems,
} from './dnd.ts'
import InlineRowInput from './InlineRowInput.tsx'
import { baseName, folderOf, itemKey, naturalCompare, type FsItem } from './types.ts'
import type { EditSource, FsUi } from './useFsUi.ts'

const EXPANDED_STORAGE_KEY = 'blossom.tree.expanded'

interface TreeFolderNode {
  name: string
  path: string
  count: number
  children: TreeFolderNode[]
}

type FlatRow =
  | { kind: 'draft'; key: string; draftKind: 'note' | 'folder'; folder: string; depth: number }
  | { kind: 'folder'; key: string; node: TreeFolderNode; depth: number; open: boolean }
  | { kind: 'note'; key: string; note: NoteSummary; depth: number }

function readExpandedStorage(): Set<string> {
  try {
    const raw = localStorage.getItem(EXPANDED_STORAGE_KEY)
    if (!raw) return new Set()
    const parsed = JSON.parse(raw)
    if (Array.isArray(parsed)) return new Set(parsed.filter((x): x is string => typeof x === 'string'))
  } catch {
    // ignore storage errors
  }
  return new Set()
}

function writeExpandedStorage(set: ReadonlySet<string>) {
  try {
    localStorage.setItem(EXPANDED_STORAGE_KEY, JSON.stringify([...set]))
  } catch {
    // ignore storage errors
  }
}

function sortFolderNodes(nodes: TreeFolderNode[], isRoot: boolean) {
  nodes.sort((a, b) => {
    if (isRoot) {
      if (a.name === 'Inbox') return -1
      if (b.name === 'Inbox') return 1
    }
    return naturalCompare(a.name, b.name)
  })
  for (const n of nodes) sortFolderNodes(n.children, false)
}

function buildFolderTree(entries: readonly FolderEntry[]): TreeFolderNode {
  const root: TreeFolderNode = { name: '', path: '', count: 0, children: [] }
  const byPath = new Map<string, TreeFolderNode>([['', root]])
  for (const e of entries) {
    if (!e.path) {
      root.count = e.notes_total
      continue
    }
    const parts = e.path.split('/')
    let parent = root
    for (let i = 0; i < parts.length; i++) {
      const p = parts.slice(0, i + 1).join('/')
      let node = byPath.get(p)
      if (!node) {
        node = { name: parts[i], path: p, count: 0, children: [] }
        byPath.set(p, node)
        parent.children.push(node)
      }
      parent = node
    }
    parent.count = e.notes_total
  }
  sortFolderNodes(root.children, true)
  return root
}

function ancestorsOf(folderPath: string): string[] {
  if (!folderPath) return []
  const parts = folderPath.split('/').filter(Boolean)
  const out: string[] = []
  for (let i = 0; i < parts.length; i++) {
    out.push(parts.slice(0, i + 1).join('/'))
  }
  return out
}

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

export default function Tree({
  route,
  version,
  fsUi,
}: {
  route: Route
  version: number
  fsUi: FsUi
}) {
  const finePointer = useFinePointer()
  const [expanded, setExpanded] = useState<Set<string>>(() => readExpandedStorage())
  const [folderNotes, setFolderNotes] = useState<Record<string, NoteSummary[]>>({})
  const [focusedRowKey, setFocusedRowKey] = useState<string>('root')
  const treeRef = useRef<HTMLDivElement>(null)

  const tree = useMemo(() => buildFolderTree(fsUi.folders), [fsUi.folders])

  const expandFolder = useCallback((path: string) => {
    if (!path) return
    setExpanded((prev) => {
      if (prev.has(path)) return prev
      const next = new Set(prev)
      for (const anc of ancestorsOf(path)) next.add(anc)
      writeExpandedStorage(next)
      return next
    })
  }, [])

  const toggleExpand = useCallback((path: string) => {
    setExpanded((prev) => {
      const next = new Set(prev)
      if (next.has(path)) next.delete(path)
      else next.add(path)
      writeExpandedStorage(next)
      return next
    })
  }, [])

  // Übergeordnete Ordner automatisch aufklappen, wenn aktive Notiz/Ordner/Entwurf darin liegt.
  const effectiveExpanded = useMemo(() => {
    const needed: string[] = []
    if (route.page === 'folder' && route.path) needed.push(...ancestorsOf(route.path))
    if (route.page === 'note' && fsUi.activeNotePath) {
      const folder = folderOf(fsUi.activeNotePath)
      if (folder) needed.push(...ancestorsOf(folder))
    }
    if (fsUi.draftCreate?.source === 'tree' && fsUi.draftCreate.folder) {
      needed.push(...ancestorsOf(fsUi.draftCreate.folder))
    }
    if (needed.length === 0) return expanded
    let missing = false
    for (const p of needed) {
      if (!expanded.has(p)) {
        missing = true
        break
      }
    }
    if (!missing) return expanded
    const next = new Set(expanded)
    for (const p of needed) next.add(p)
    return next
  }, [expanded, route, fsUi.activeNotePath, fsUi.draftCreate])

  // Notizen pro aufgeklapptem Ordner (und Wurzel) lazy über /folders/list laden.
  const openPathsKey = useMemo(() => {
    const existing = new Set(fsUi.folders.map((f) => f.path))
    const openList = ['']
    for (const p of effectiveExpanded) {
      if (existing.has(p)) openList.push(p)
    }
    openList.sort()
    return openList.join('\n')
  }, [effectiveExpanded, fsUi.folders])

  useEffect(() => {
    let stale = false
    const paths = openPathsKey.split('\n')
    Promise.all(
      paths.map((p) =>
        api
          .folder(p)
          .then((listing) => [p, listing.notes] as const)
          .catch(() => null),
      ),
    ).then((results) => {
      if (stale) return
      setFolderNotes((prev) => {
        const next = { ...prev }
        for (const r of results) {
          if (!r) continue
          const [p, notes] = r
          next[p] = [...notes].sort((a, b) => naturalCompare(a.title, b.title))
        }
        return next
      })
    })
    return () => {
      stale = true
    }
  }, [openPathsKey, version])

  // Aktive Notiz im Baum sichtbar halten.
  useEffect(() => {
    if (route.page !== 'note') return
    const el = treeRef.current?.querySelector<HTMLElement>(`[data-tree-key="note:${CSS.escape(route.id)}"]`)
    el?.scrollIntoView({ block: 'nearest' })
  }, [route, folderNotes])

  const flatRows = useMemo<FlatRow[]>(() => {
    const rows: FlatRow[] = []
    const draft = fsUi.draftCreate?.source === 'tree' ? fsUi.draftCreate : null

    const visitFolderContent = (folderPath: string, childFolders: TreeFolderNode[], depth: number) => {
      if (draft && draft.folder === folderPath) {
        rows.push({
          kind: 'draft',
          key: `draft:${draft.kind}:${folderPath}`,
          draftKind: draft.kind,
          folder: folderPath,
          depth,
        })
      }
      for (const child of childFolders) {
        const isOpen = effectiveExpanded.has(child.path)
        rows.push({
          kind: 'folder',
          key: `folder:${child.path}`,
          node: child,
          depth,
          open: isOpen,
        })
        if (isOpen) {
          visitFolderContent(child.path, child.children, depth + 1)
        }
      }
      const notes = folderNotes[folderPath] ?? []
      for (const note of notes) {
        rows.push({
          kind: 'note',
          key: `note:${note.id}`,
          note,
          depth,
        })
      }
    }

    visitFolderContent('', tree.children, 0)
    return rows
  }, [tree, effectiveExpanded, folderNotes, fsUi.draftCreate])

  const selectableItems = useMemo<FsItem[]>(() => {
    const out: FsItem[] = []
    for (const r of flatRows) {
      if (r.kind === 'folder') {
        out.push({ kind: 'folder', path: r.node.path, name: r.node.name, notesTotal: r.node.count })
      } else if (r.kind === 'note') {
        out.push({ kind: 'note', id: r.note.id, title: r.note.title, path: r.note.path, version: r.note.version })
      }
    }
    return out
  }, [flatRows])

  const selectableItemsRef = useRef(selectableItems)
  const selectedMapRef = useRef(fsUi.selectedMap)
  const selectionModeRef = useRef(fsUi.selectionMode)

  useEffect(() => {
    selectableItemsRef.current = selectableItems
  }, [selectableItems])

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
    openRootMenu,
    moveItemsTo,
    commitRename,
    stopRename,
    commitCreate,
    stopCreate,
  } = fsUi

  const handleRowClick = useCallback(
    (e: React.MouseEvent, item: FsItem) => {
      setFocusedItem(item)
      setFocusedRowKey(itemKey(item))
      if (e.shiftKey) {
        e.preventDefault()
        selectRange(selectableItemsRef.current, item)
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

  const handleDragStart = useCallback(
    (e: React.DragEvent<HTMLElement>, item: FsItem) => {
      const k = itemKey(item)
      const selected = selectedMapRef.current
      const items = selected.has(k) && selected.size > 0 ? [...selected.values()] : [item]
      setDragItems(items)
      e.dataTransfer.effectAllowed = 'move'
      e.dataTransfer.setData('application/x-blossom-fs', JSON.stringify(items))
      e.dataTransfer.setData('text/plain', item.kind === 'folder' ? item.path : item.title)
    },
    [],
  )

  const handleDropOnFolder = useCallback(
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

  const handleTreeKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if ((e.target as HTMLElement).tagName === 'INPUT') return
      const keys = ['root', ...flatRows.filter((r) => r.kind !== 'draft').map((r) => r.key)]
      const curIdx = Math.max(0, keys.indexOf(focusedRowKey))

      const focusKey = (k: string) => {
        setFocusedRowKey(k)
        const row = flatRows.find((r) => r.key === k)
        if (row?.kind === 'folder') {
          setFocusedItem({ kind: 'folder', path: row.node.path, name: row.node.name, notesTotal: row.node.count })
        } else if (row?.kind === 'note') {
          setFocusedItem({
            kind: 'note',
            id: row.note.id,
            title: row.note.title,
            path: row.note.path,
            version: row.note.version,
          })
        } else {
          setFocusedItem(null)
        }
        requestAnimationFrame(() => {
          treeRef.current?.querySelector<HTMLElement>(`[data-tree-key="${CSS.escape(k)}"]`)?.focus()
        })
      }

      if (e.key === 'ArrowDown') {
        e.preventDefault()
        focusKey(keys[Math.min(keys.length - 1, curIdx + 1)])
      } else if (e.key === 'ArrowUp') {
        e.preventDefault()
        focusKey(keys[Math.max(0, curIdx - 1)])
      } else if (e.key === 'ArrowRight') {
        const row = flatRows.find((r) => r.key === focusedRowKey)
        if (row?.kind === 'folder') {
          e.preventDefault()
          if (!row.open) expandFolder(row.node.path)
          else if (curIdx + 1 < keys.length) focusKey(keys[curIdx + 1])
        }
      } else if (e.key === 'ArrowLeft') {
        const row = flatRows.find((r) => r.key === focusedRowKey)
        if (row?.kind === 'folder' && row.open) {
          e.preventDefault()
          toggleExpand(row.node.path)
        } else if (row && row.kind !== 'draft') {
          e.preventDefault()
          const parentPath = row.kind === 'folder' ? folderOf(row.node.path) : folderOf(row.note.path)
          focusKey(parentPath ? `folder:${parentPath}` : 'root')
        }
      } else if (e.key === 'Enter') {
        const row = flatRows.find((r) => r.key === focusedRowKey)
        if (!row && focusedRowKey === 'root') {
          e.preventDefault()
          navigate({ page: 'folder', path: '' })
        } else if (row?.kind === 'folder') {
          e.preventDefault()
          navigate({ page: 'folder', path: row.node.path })
        } else if (row?.kind === 'note') {
          e.preventDefault()
          navigate({ page: 'note', id: row.note.id })
        }
      }
    },
    [expandFolder, flatRows, focusedRowKey, setFocusedItem, toggleExpand],
  )

  const currentFolder = route.page === 'folder' ? route.path : null
  const activeNoteId = route.page === 'note' ? route.id : null
  const rootMenuLongPress = useLongPress((x, y) => openRootMenu('', x, y, 'tree'))

  const handleRowFocus = useCallback(
    (item: FsItem) => {
      setFocusedRowKey(itemKey(item))
      setFocusedItem(item)
    },
    [setFocusedItem],
  )

  const openMenuFromButton = useCallback(
    (e: React.MouseEvent<HTMLButtonElement>, item: FsItem, source: EditSource) => {
      e.preventDefault()
      e.stopPropagation()
      const rect = e.currentTarget.getBoundingClientRect()
      openItemMenu(item, rect.left, rect.bottom + 4, source)
    },
    [openItemMenu],
  )

  return (
    <div
      ref={treeRef}
      className="tree"
      role="tree"
      aria-label="Dateibaum"
      onKeyDown={handleTreeKeyDown}
      onContextMenu={(e) => {
        if (e.target === e.currentTarget) {
          e.preventDefault()
          openRootMenu('', e.clientX, e.clientY, 'tree')
        }
      }}
      onDragOver={(e) => {
        if (e.target === e.currentTarget) handleFolderDragOver(e, '')
      }}
      onDragLeave={handleFolderDragLeave}
      onDrop={(e) => {
        if (e.target === e.currentTarget) handleDropOnFolder(e, '')
      }}
    >
      <div
        role="treeitem"
        aria-level={1}
        aria-selected={currentFolder === ''}
        tabIndex={focusedRowKey === 'root' ? 0 : -1}
        data-tree-key="root"
        className={`tree-row tree-root${currentFolder === '' ? ' active' : ''}`}
        onClick={() => {
          setFocusedRowKey('root')
          setFocusedItem(null)
          navigate({ page: 'folder', path: '' })
        }}
        onContextMenu={(e) => {
          e.preventDefault()
          e.stopPropagation()
          openRootMenu('', e.clientX, e.clientY, 'tree')
        }}
        onDragOver={(e) => handleFolderDragOver(e, '')}
        onDragLeave={handleFolderDragLeave}
        onDrop={(e) => handleDropOnFolder(e, '')}
        onPointerDown={rootMenuLongPress.onPointerDown}
        onPointerMove={rootMenuLongPress.onPointerMove}
        onPointerUp={rootMenuLongPress.onPointerUp}
        onPointerCancel={rootMenuLongPress.onPointerCancel}
      >
        <span className="tree-label">Alle Ordner</span>
        <span className="count">{tree.count || ''}</span>
        <button
          type="button"
          className="tree-more"
          aria-label="Aktionen für Alle Ordner"
          onClick={(e) => {
            e.stopPropagation()
            const rect = e.currentTarget.getBoundingClientRect()
            openRootMenu('', rect.left, rect.bottom + 4, 'tree')
          }}
        >
          ⋯
        </button>
      </div>

      {flatRows.map((row) => {
        if (row.kind === 'draft') {
          return (
            <div
              key={row.key}
              className="tree-row tree-draft"
              style={{ paddingLeft: `${0.5 + row.depth * 0.9}rem` }}
            >
              <span className="twisty" aria-hidden="true">
                {row.draftKind === 'folder' ? '📁' : '📄'}
              </span>
              <InlineRowInput
                initialValue=""
                placeholder={row.draftKind === 'folder' ? 'Ordnername …' : 'Notiztitel …'}
                ariaLabel={row.draftKind === 'folder' ? 'Neuer Ordner' : 'Neue Notiz'}
                onCommit={(val) => commitCreate(row.draftKind, row.folder, val)}
                onCancel={stopCreate}
              />
            </div>
          )
        }

        if (row.kind === 'folder') {
          const isEditing = fsUi.editing?.source === 'tree' && fsUi.editing.key === row.key
          const isSelected = fsUi.selectedMap.has(row.key)
          return (
            <TreeFolderRow
              key={row.key}
              node={row.node}
              depth={row.depth}
              open={row.open}
              active={currentFolder === row.node.path}
              selected={isSelected}
              selectionMode={fsUi.selectionMode}
              editing={isEditing}
              focused={focusedRowKey === row.key}
              finePointer={finePointer}
              onToggleExpand={toggleExpand}
              onExpandFolder={expandFolder}
              onRowClick={handleRowClick}
              onRowFocus={handleRowFocus}
              onToggleSelect={toggleSelectItem}
              onOpenMenu={openItemMenu}
              onMenuButton={openMenuFromButton}
              onDragStart={handleDragStart}
              onDropFolder={handleDropOnFolder}
              onCommitRename={commitRename}
              onCancelRename={stopRename}
            />
          )
        }

        const isEditing = fsUi.editing?.source === 'tree' && fsUi.editing.key === row.key
        const isSelected = fsUi.selectedMap.has(row.key)
        return (
          <TreeNoteRow
            key={row.key}
            note={row.note}
            depth={row.depth}
            active={activeNoteId === row.note.id}
            selected={isSelected}
            selectionMode={fsUi.selectionMode}
            editing={isEditing}
            focused={focusedRowKey === row.key}
            finePointer={finePointer}
            onRowClick={handleRowClick}
            onRowFocus={handleRowFocus}
            onToggleSelect={toggleSelectItem}
            onOpenMenu={openItemMenu}
            onMenuButton={openMenuFromButton}
            onDragStart={handleDragStart}
            onCommitRename={commitRename}
            onCancelRename={stopRename}
          />
        )
      })}
    </div>
  )
}

const TreeFolderRow = memo(function TreeFolderRow({
  node,
  depth,
  open,
  active,
  selected,
  selectionMode,
  editing,
  focused,
  finePointer,
  onToggleExpand,
  onExpandFolder,
  onRowClick,
  onRowFocus,
  onToggleSelect,
  onOpenMenu,
  onMenuButton,
  onDragStart,
  onDropFolder,
  onCommitRename,
  onCancelRename,
}: {
  node: TreeFolderNode
  depth: number
  open: boolean
  active: boolean
  selected: boolean
  selectionMode: boolean
  editing: boolean
  focused: boolean
  finePointer: boolean
  onToggleExpand: (path: string) => void
  onExpandFolder: (path: string) => void
  onRowClick: (e: React.MouseEvent, item: FsItem) => void
  onRowFocus: (item: FsItem) => void
  onToggleSelect: (item: FsItem) => void
  onOpenMenu: (item: FsItem, x: number, y: number, source: EditSource) => void
  onMenuButton: (e: React.MouseEvent<HTMLButtonElement>, item: FsItem, source: EditSource) => void
  onDragStart: (e: React.DragEvent<HTMLElement>, item: FsItem) => void
  onDropFolder: (e: React.DragEvent<HTMLElement>, targetFolder: string) => void
  onCommitRename: (item: FsItem, newName: string) => Promise<void>
  onCancelRename: () => void
}) {
  const item: FsItem = useMemo(
    () => ({ kind: 'folder', path: node.path, name: node.name, notesTotal: node.count }),
    [node.path, node.name, node.count],
  )
  const lp = useLongPress((x, y) => onOpenMenu(item, x, y, 'tree'))
  const hasContent = node.children.length > 0 || node.count > 0

  return (
    <div
      role="treeitem"
      aria-level={depth + 2}
      aria-expanded={open}
      aria-selected={selectionMode ? selected : active}
      aria-current={active ? 'page' : undefined}
      tabIndex={focused ? 0 : -1}
      data-tree-key={`folder:${node.path}`}
      draggable={finePointer && !editing}
      className={`tree-row${active ? ' active' : ''}${selected ? ' selected' : ''}`}
      style={{ paddingLeft: `${0.5 + depth * 0.9}rem` }}
      onClick={(e) => {
        if (lp.wasLongPress()) return
        onRowClick(e, item)
      }}
      onFocus={() => onRowFocus(item)}
      onContextMenu={(e) => {
        e.preventDefault()
        e.stopPropagation()
        onOpenMenu(item, e.clientX, e.clientY, 'tree')
      }}
      onDragStart={(e) => onDragStart(e, item)}
      onDragEnd={clearDragState}
      onDragOver={(e) => handleFolderDragOver(e, node.path, onExpandFolder)}
      onDragLeave={handleFolderDragLeave}
      onDrop={(e) => onDropFolder(e, node.path)}
      onPointerDown={lp.onPointerDown}
      onPointerMove={lp.onPointerMove}
      onPointerUp={lp.onPointerUp}
      onPointerCancel={lp.onPointerCancel}
    >
      {selectionMode && (
        <input
          type="checkbox"
          className="tree-check"
          checked={selected}
          aria-label={`${node.name} auswählen`}
          onClick={(e) => e.stopPropagation()}
          onChange={() => onToggleSelect(item)}
        />
      )}
      <button
        type="button"
        className={`twisty${hasContent ? '' : ' empty'}`}
        tabIndex={-1}
        aria-label={open ? `${node.name} zuklappen` : `${node.name} aufklappen`}
        onClick={(e) => {
          e.stopPropagation()
          onToggleExpand(node.path)
        }}
      >
        {open ? '▾' : '▸'}
      </button>
      {editing ? (
        <InlineRowInput
          initialValue={baseName(node.path)}
          ariaLabel="Ordner umbenennen"
          onCommit={(val) => onCommitRename(item, val)}
          onCancel={onCancelRename}
        />
      ) : (
        <>
          <span className="tree-label" title={node.path}>
            {node.name}
          </span>
          <span className="count">{node.count || ''}</span>
          <button
            type="button"
            className="tree-more"
            aria-label={`Aktionen für ${node.name}`}
            onClick={(e) => onMenuButton(e, item, 'tree')}
          >
            ⋯
          </button>
        </>
      )}
    </div>
  )
})

const TreeNoteRow = memo(function TreeNoteRow({
  note,
  depth,
  active,
  selected,
  selectionMode,
  editing,
  focused,
  finePointer,
  onRowClick,
  onRowFocus,
  onToggleSelect,
  onOpenMenu,
  onMenuButton,
  onDragStart,
  onCommitRename,
  onCancelRename,
}: {
  note: NoteSummary
  depth: number
  active: boolean
  selected: boolean
  selectionMode: boolean
  editing: boolean
  focused: boolean
  finePointer: boolean
  onRowClick: (e: React.MouseEvent, item: FsItem) => void
  onRowFocus: (item: FsItem) => void
  onToggleSelect: (item: FsItem) => void
  onOpenMenu: (item: FsItem, x: number, y: number, source: EditSource) => void
  onMenuButton: (e: React.MouseEvent<HTMLButtonElement>, item: FsItem, source: EditSource) => void
  onDragStart: (e: React.DragEvent<HTMLElement>, item: FsItem) => void
  onCommitRename: (item: FsItem, newName: string) => Promise<void>
  onCancelRename: () => void
}) {
  const item: FsItem = useMemo(
    () => ({ kind: 'note', id: note.id, title: note.title, path: note.path, version: note.version }),
    [note.id, note.title, note.path, note.version],
  )
  const lp = useLongPress((x, y) => onOpenMenu(item, x, y, 'tree'))

  return (
    <div
      role="treeitem"
      aria-level={depth + 2}
      aria-selected={selectionMode ? selected : active}
      aria-current={active ? 'page' : undefined}
      tabIndex={focused ? 0 : -1}
      data-tree-key={`note:${note.id}`}
      draggable={finePointer && !editing}
      className={`tree-row tree-note${active ? ' active' : ''}${selected ? ' selected' : ''}`}
      style={{ paddingLeft: `${0.5 + depth * 0.9}rem` }}
      onClick={(e) => {
        if (lp.wasLongPress()) return
        onRowClick(e, item)
      }}
      onFocus={() => onRowFocus(item)}
      onContextMenu={(e) => {
        e.preventDefault()
        e.stopPropagation()
        onOpenMenu(item, e.clientX, e.clientY, 'tree')
      }}
      onDragStart={(e) => onDragStart(e, item)}
      onDragEnd={clearDragState}
      onPointerDown={lp.onPointerDown}
      onPointerMove={lp.onPointerMove}
      onPointerUp={lp.onPointerUp}
      onPointerCancel={lp.onPointerCancel}
    >
      {selectionMode && (
        <input
          type="checkbox"
          className="tree-check"
          checked={selected}
          aria-label={`${note.title} auswählen`}
          onClick={(e) => e.stopPropagation()}
          onChange={() => onToggleSelect(item)}
        />
      )}
      <span className="twisty note-dot" aria-hidden="true">
        •
      </span>
      {editing ? (
        <InlineRowInput
          initialValue={note.title}
          ariaLabel="Notiz umbenennen"
          onCommit={(val) => onCommitRename(item, val)}
          onCancel={onCancelRename}
        />
      ) : (
        <>
          <span className="tree-label" title={note.path}>
            {note.title}
          </span>
          <button
            type="button"
            className="tree-more"
            aria-label={`Aktionen für ${note.title}`}
            onClick={(e) => onMenuButton(e, item, 'tree')}
          >
            ⋯
          </button>
        </>
      )}
    </div>
  )
})
