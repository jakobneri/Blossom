import type { Route } from '../router.ts'
import { clearDragState, getDragItems } from './dnd.ts'
import { folderOf } from './types.ts'
import type { EditSource, FsUi } from './useFsUi.ts'

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false
  if (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT') {
    return true
  }
  if (target.isContentEditable) return true
  return target.closest('.cm-editor') !== null
}

/**
 * Registriert den globalen Tastatur-Handler für Dateisystem-Shortcuts am Desktop.
 */
export function registerFsShortcuts({
  getFsUi,
  getRoute,
  onToggleSidebar,
}: {
  getFsUi: () => FsUi
  getRoute: () => Route
  onToggleSidebar: () => void
}): () => void {
  const onKeyDown = (e: KeyboardEvent) => {
    const fsUi = getFsUi()
    const mod = (e.ctrlKey || e.metaKey) && !e.altKey
    const lower = e.key.toLowerCase()

    // Strg+P: Schnellwechsler (auch aus Eingabefeldern/Editor heraus)
    if (mod && !e.shiftKey && lower === 'p') {
      e.preventDefault()
      fsUi.setQuickOpen(true)
      return
    }

    // Strg+\: Baum ein-/ausblenden
    if (mod && !e.shiftKey && (e.key === '\\' || e.code === 'Backslash')) {
      e.preventDefault()
      onToggleSidebar()
      return
    }

    if (e.key === 'Escape') {
      if (getDragItems()) {
        clearDragState()
      } else if (
        fsUi.selectionMode &&
        !fsUi.menu &&
        !fsUi.movePickerItems &&
        !fsUi.deleteConfirm &&
        !fsUi.quickOpen &&
        !fsUi.editing &&
        !fsUi.draftCreate
      ) {
        fsUi.clearSelection()
      }
      return
    }

    // Ab hier nicht in Eingabefeldern oder offenen Dialogen aktiv.
    if (isEditableTarget(e.target)) return
    if (fsUi.quickOpen || fsUi.movePickerItems || fsUi.deleteConfirm || fsUi.menu || fsUi.editing) return

    const route = getRoute()
    const inTree =
      document.activeElement instanceof HTMLElement &&
      document.activeElement.closest('[role="tree"]') !== null

    const targetFolder = (() => {
      if (inTree && fsUi.focusedItem) {
        return fsUi.focusedItem.kind === 'folder'
          ? fsUi.focusedItem.path
          : folderOf(fsUi.focusedItem.path)
      }
      if (route.page === 'folder') return route.path
      if (route.page === 'note' && fsUi.activeNotePath) return folderOf(fsUi.activeNotePath)
      return 'Inbox'
    })()

    const source: EditSource = inTree ? 'tree' : route.page === 'folder' ? 'folder' : 'tree'

    // Strg+Umschalt+N: Neuer Ordner
    if (mod && e.shiftKey && lower === 'n') {
      e.preventDefault()
      fsUi.startCreate('folder', targetFolder, source)
      return
    }

    // Strg+N: Neue Notiz
    if (mod && !e.shiftKey && lower === 'n') {
      e.preventDefault()
      fsUi.startCreate('note', targetFolder, source)
      return
    }

    // F2: Fokussiertes Element umbenennen
    if (e.key === 'F2' && !mod && !e.shiftKey && !e.altKey) {
      const target =
        fsUi.focusedItem ?? (fsUi.selectedItems.length === 1 ? fsUi.selectedItems[0] : null)
      if (target) {
        e.preventDefault()
        fsUi.startRename(target, source)
      }
      return
    }

    // Entf: Ausgewählte oder fokussierte Elemente löschen
    if (e.key === 'Delete' && !mod && !e.altKey) {
      const items =
        fsUi.selectedItems.length > 0
          ? fsUi.selectedItems
          : fsUi.focusedItem
            ? [fsUi.focusedItem]
            : []
      if (items.length > 0) {
        e.preventDefault()
        void fsUi.requestDelete(items)
      }
    }
  }

  addEventListener('keydown', onKeyDown)
  addEventListener('dragend', clearDragState)
  return () => {
    removeEventListener('keydown', onKeyDown)
    removeEventListener('dragend', clearDragState)
  }
}
