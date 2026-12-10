import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, type FolderEntry, type Note } from '../api.ts'
import type { ToastItem } from '../components/Toast.tsx'
import { navigate, type Route } from '../router.ts'
import {
  createFolder,
  createNote,
  duplicateNote,
  inspectFolderForDelete,
  moveTo,
  remove,
  rename,
  type ActionContext,
} from './actions.ts'
import type { DeleteConfirmState, MenuEntry, MenuState } from './ContextMenu.tsx'
import { baseName, folderOf, itemKey, type FsItem } from './types.ts'

export type EditSource = 'tree' | 'folder'

export interface EditingState {
  key: string
  item: FsItem
  source: EditSource
}

export interface DraftCreateState {
  kind: 'note' | 'folder'
  folder: string
  source: EditSource
}

export function useFsUi({
  route,
  treeVersion,
  pushToast,
  refreshTree,
}: {
  route: Route
  treeVersion: number
  pushToast: (toast: Omit<ToastItem, 'id'>) => void
  refreshTree: () => void
}) {
  const [folders, setFolders] = useState<FolderEntry[]>([])
  const [activeNoteInfo, setActiveNoteInfo] = useState<{ id: string; path: string } | null>(null)
  const [selectionMode, setSelectionMode] = useState(false)
  const [selectedMap, setSelectedMap] = useState<Map<string, FsItem>>(() => new Map())
  const lastSelectedKeyRef = useRef<string | null>(null)

  const [menu, setMenu] = useState<MenuState | null>(null)
  const [movePickerItems, setMovePickerItems] = useState<FsItem[] | null>(null)
  const [deleteConfirm, setDeleteConfirm] = useState<DeleteConfirmState | null>(null)
  const [editing, setEditing] = useState<EditingState | null>(null)
  const [draftCreate, setDraftCreate] = useState<DraftCreateState | null>(null)
  const [quickOpen, setQuickOpen] = useState(false)
  const [focusedItem, setFocusedItem] = useState<FsItem | null>(null)

  const [sidebarCollapsed, setSidebarCollapsed] = useState<boolean>(() => {
    try {
      if (new URLSearchParams(location.search).get('win') === '1') return true
      return localStorage.getItem('blossom.sidebar.collapsed') === '1'
    } catch {
      return false
    }
  })

  const toggleSidebarCollapsed = useCallback(() => {
    setSidebarCollapsed((prev) => {
      const next = !prev
      try {
        localStorage.setItem('blossom.sidebar.collapsed', next ? '1' : '0')
      } catch {
        // ignore storage errors
      }
      return next
    })
  }, [])

  // Baum laden nach jeder Aktion (kein Polling).
  useEffect(() => {
    let stale = false
    api
      .folders()
      .then((list) => {
        if (!stale) setFolders(list)
      })
      .catch(() => {
        if (!stale) setFolders([])
      })
    return () => {
      stale = true
    }
  }, [treeVersion])

  // Aktiven Notizpfad ermitteln, damit der Baum übergeordnete Ordner aufklappen kann.
  useEffect(() => {
    if (route.page !== 'note') return
    let stale = false
    api
      .note(route.id)
      .then((n) => {
        if (!stale) setActiveNoteInfo({ id: n.id, path: n.path })
      })
      .catch(() => undefined)
    return () => {
      stale = true
    }
  }, [route, treeVersion])

  const activeNotePath =
    route.page === 'note' && activeNoteInfo?.id === route.id ? activeNoteInfo.path : null

  const routeRef = useRef(route)
  useEffect(() => {
    routeRef.current = route
  }, [route])

  const actionCtx = useMemo<ActionContext>(
    () => ({
      pushToast,
      onTreeChanged: refreshTree,
      onFolderRenamed: (fromPath, toPath) => {
        const cur = routeRef.current
        if (cur.page === 'folder') {
          if (cur.path === fromPath) {
            navigate({ page: 'folder', path: toPath })
          } else if (cur.path.startsWith(`${fromPath}/`)) {
            navigate({ page: 'folder', path: `${toPath}${cur.path.slice(fromPath.length)}` })
          }
        }
      },
      onFolderRemoved: (path) => {
        const cur = routeRef.current
        if (cur.page === 'folder' && (cur.path === path || cur.path.startsWith(`${path}/`))) {
          navigate({ page: 'folder', path: folderOf(path) })
        }
      },
      onNoteRemoved: (note: Note) => {
        const cur = routeRef.current
        if (cur.page === 'note' && cur.id === note.id) {
          navigate({ page: 'folder', path: folderOf(note.path) })
        }
      },
    }),
    [pushToast, refreshTree],
  )

  const clearSelection = useCallback(() => {
    setSelectionMode(false)
    setSelectedMap(new Map())
    lastSelectedKeyRef.current = null
  }, [])

  const toggleSelectionMode = useCallback(() => {
    setSelectionMode((prev) => {
      if (prev) {
        setSelectedMap(new Map())
        lastSelectedKeyRef.current = null
        return false
      }
      return true
    })
  }, [])

  const toggleSelectItem = useCallback((item: FsItem) => {
    const k = itemKey(item)
    setSelectionMode(true)
    setSelectedMap((prev) => {
      const next = new Map(prev)
      if (next.has(k)) next.delete(k)
      else next.set(k, item)
      return next
    })
    lastSelectedKeyRef.current = k
  }, [])

  const selectRange = useCallback((visibleItems: readonly FsItem[], target: FsItem) => {
    const targetKey = itemKey(target)
    const anchorKey = lastSelectedKeyRef.current
    if (!anchorKey) {
      toggleSelectItem(target)
      return
    }
    const keys = visibleItems.map(itemKey)
    const a = keys.indexOf(anchorKey)
    const b = keys.indexOf(targetKey)
    if (a === -1 || b === -1) {
      toggleSelectItem(target)
      return
    }
    const [lo, hi] = a <= b ? [a, b] : [b, a]
    setSelectionMode(true)
    setSelectedMap((prev) => {
      const next = new Map(prev)
      for (let i = lo; i <= hi; i++) {
        next.set(keys[i], visibleItems[i])
      }
      return next
    })
  }, [toggleSelectItem])

  const startRename = useCallback((item: FsItem, source: EditSource) => {
    setDraftCreate(null)
    setEditing({ key: itemKey(item), item, source })
  }, [])

  const stopRename = useCallback(() => setEditing(null), [])

  const startCreate = useCallback((kind: 'note' | 'folder', folder: string, source: EditSource) => {
    setEditing(null)
    setDraftCreate({ kind, folder, source })
  }, [])

  const stopCreate = useCallback(() => setDraftCreate(null), [])

  const commitRename = useCallback(
    async (item: FsItem, newName: string) => {
      await rename(actionCtx, item, newName)
      setEditing(null)
    },
    [actionCtx],
  )

  const commitCreate = useCallback(
    async (kind: 'note' | 'folder', folder: string, name: string) => {
      if (kind === 'note') {
        const created = await createNote(actionCtx, { folder, title: name })
        setDraftCreate(null)
        navigate({ page: 'note', id: created.id })
      } else {
        await createFolder(actionCtx, folder, name)
        setDraftCreate(null)
      }
    },
    [actionCtx],
  )

  const requestDelete = useCallback(
    async (items: readonly FsItem[]) => {
      if (items.length === 0) return
      const foldersToDel = items.filter((i): i is Extract<FsItem, { kind: 'folder' }> => i.kind === 'folder')

      if (foldersToDel.length > 0) {
        let totalNotes = 0
        let anySubfolders = false
        for (const f of foldersToDel) {
          const info = await inspectFolderForDelete(f.path, folders)
          totalNotes += info.notesCount
          if (info.hasSubfolders) anySubfolders = true
        }
        const extraNotes = items.filter((i) => i.kind === 'note').length
        const combinedNotes = totalNotes + extraNotes

        if (combinedNotes > 0 || anySubfolders || foldersToDel.length > 1) {
          const singleFolder = foldersToDel.length === 1 && extraNotes === 0
          const title = singleFolder
            ? `Ordner „${baseName(foldersToDel[0].path)}“ löschen?`
            : `${items.length} Elemente löschen?`
          const countText =
            combinedNotes === 0
              ? 'Enthält Unterordner. Landet im Papierkorb.'
              : combinedNotes === 1
                ? '1 Notiz im Ordner. Landet im Papierkorb.'
                : `${combinedNotes} Notizen im Ordner. Landet im Papierkorb.`
          setDeleteConfirm({
            title,
            detail: countText,
            onConfirm: async () => {
              try {
                await remove(actionCtx, items)
                clearSelection()
              } catch (e) {
                pushToast({
                  text: `Löschen fehlgeschlagen: ${e instanceof Error ? e.message : String(e)}`,
                  tone: 'error',
                  durationMs: 6000,
                })
              }
            },
          })
          return
        }
      }

      try {
        await remove(actionCtx, items)
        clearSelection()
      } catch (e) {
        pushToast({
          text: `Löschen fehlgeschlagen: ${e instanceof Error ? e.message : String(e)}`,
          tone: 'error',
          durationMs: 6000,
        })
      }
    },
    [actionCtx, clearSelection, folders, pushToast],
  )

  const openItemMenu = useCallback(
    (item: FsItem, x: number, y: number, source: EditSource) => {
      setFocusedItem(item)
      if (item.kind === 'note') {
        const entries: MenuEntry[] = [
          {
            id: 'open',
            label: 'Öffnen',
            onSelect: () => navigate({ page: 'note', id: item.id }),
          },
          {
            id: 'rename',
            label: 'Umbenennen',
            shortcut: 'F2',
            onSelect: () => startRename(item, source),
          },
          {
            id: 'move',
            label: 'Verschieben nach…',
            onSelect: () => setMovePickerItems([item]),
          },
          {
            id: 'duplicate',
            label: 'Duplizieren',
            onSelect: () => {
              void duplicateNote(actionCtx, item.id).catch((e) =>
                pushToast({
                  text: `Duplizieren fehlgeschlagen: ${e instanceof Error ? e.message : String(e)}`,
                  tone: 'error',
                  durationMs: 6000,
                }),
              )
            },
          },
          {
            id: 'select',
            label: 'Auswählen',
            onSelect: () => toggleSelectItem(item),
          },
          {
            id: 'delete',
            label: 'Löschen',
            shortcut: 'Entf',
            danger: true,
            onSelect: () => void requestDelete([item]),
          },
        ]
        setMenu({ title: item.title, x, y, entries })
        return
      }

      const entries: MenuEntry[] = [
        {
          id: 'new-note',
          label: 'Neue Notiz',
          onSelect: () => startCreate('note', item.path, source),
        },
        {
          id: 'new-folder',
          label: 'Neuer Unterordner',
          onSelect: () => startCreate('folder', item.path, source),
        },
        {
          id: 'rename',
          label: 'Umbenennen',
          shortcut: 'F2',
          onSelect: () => startRename(item, source),
        },
        {
          id: 'move',
          label: 'Verschieben nach…',
          onSelect: () => setMovePickerItems([item]),
        },
        {
          id: 'select',
          label: 'Auswählen',
          onSelect: () => toggleSelectItem(item),
        },
        {
          id: 'delete',
          label: 'Löschen',
          shortcut: 'Entf',
          danger: true,
          onSelect: () => void requestDelete([item]),
        },
      ]
      setMenu({ title: baseName(item.path), x, y, entries })
    },
    [actionCtx, pushToast, requestDelete, startCreate, startRename, toggleSelectItem],
  )

  const openRootMenu = useCallback(
    (folderPath: string, x: number, y: number, source: EditSource) => {
      const entries: MenuEntry[] = [
        {
          id: 'new-note',
          label: 'Neue Notiz',
          shortcut: 'Strg+N',
          onSelect: () => startCreate('note', folderPath, source),
        },
        {
          id: 'new-folder',
          label: 'Neuer Ordner',
          shortcut: 'Strg+Umschalt+N',
          onSelect: () => startCreate('folder', folderPath, source),
        },
      ]
      setMenu({ title: folderPath ? baseName(folderPath) : 'Alle Ordner', x, y, entries })
    },
    [startCreate],
  )

  const moveItemsTo = useCallback(
    async (items: readonly FsItem[], targetFolder: string) => {
      await moveTo(actionCtx, items, targetFolder)
      clearSelection()
    },
    [actionCtx, clearSelection],
  )

  const createFolderInPicker = useCallback(
    (parentFolder: string, name: string) => createFolder(actionCtx, parentFolder, name),
    [actionCtx],
  )

  const selectedItems = useMemo(() => [...selectedMap.values()], [selectedMap])

  return {
    folders,
    actionCtx,
    activeNotePath,
    selectionMode,
    selectedMap,
    selectedItems,
    toggleSelectionMode,
    toggleSelectItem,
    selectRange,
    clearSelection,
    menu,
    openCustomMenu: setMenu,
    closeMenu: useCallback(() => setMenu(null), []),
    openItemMenu,
    openRootMenu,
    movePickerItems,
    openMovePicker: setMovePickerItems,
    closeMovePicker: useCallback(() => setMovePickerItems(null), []),
    moveItemsTo,
    createFolderInPicker,
    deleteConfirm,
    closeDeleteConfirm: useCallback(() => setDeleteConfirm(null), []),
    requestDelete,
    editing,
    startRename,
    stopRename,
    commitRename,
    draftCreate,
    startCreate,
    stopCreate,
    commitCreate,
    quickOpen,
    setQuickOpen,
    focusedItem,
    setFocusedItem,
    sidebarCollapsed,
    toggleSidebarCollapsed,
  }
}

export type FsUi = ReturnType<typeof useFsUi>
