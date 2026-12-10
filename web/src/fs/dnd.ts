import { isValidDropTarget, type FsItem } from './types.ts'

let currentDragItems: FsItem[] | null = null
let activeHoverEl: HTMLElement | null = null
let hoverExpandTimer: ReturnType<typeof setTimeout> | undefined
let hoverExpandPath: string | null = null

export function setDragItems(items: FsItem[] | null) {
  currentDragItems = items && items.length > 0 ? items : null
}

export function getDragItems(): FsItem[] | null {
  return currentDragItems
}

export function clearDropHighlight() {
  if (activeHoverEl) {
    activeHoverEl.classList.remove('drop-valid')
    activeHoverEl = null
  }
}

export function clearHoverExpand() {
  clearTimeout(hoverExpandTimer)
  hoverExpandTimer = undefined
  hoverExpandPath = null
}

export function clearDragState() {
  currentDragItems = null
  clearDropHighlight()
  clearHoverExpand()
}

export function handleFolderDragOver(
  e: React.DragEvent<HTMLElement>,
  targetFolder: string,
  onExpandFolder?: (folder: string) => void,
) {
  const items = currentDragItems
  if (!items || items.length === 0) return
  const valid = isValidDropTarget(items, targetFolder)
  if (!valid) {
    e.dataTransfer.dropEffect = 'none'
    if (activeHoverEl === e.currentTarget) {
      clearDropHighlight()
    }
    return
  }
  e.preventDefault()
  e.dataTransfer.dropEffect = 'move'
  if (activeHoverEl !== e.currentTarget) {
    clearDropHighlight()
    activeHoverEl = e.currentTarget
    activeHoverEl.classList.add('drop-valid')
  }
  if (onExpandFolder && targetFolder !== '' && hoverExpandPath !== targetFolder) {
    clearHoverExpand()
    hoverExpandPath = targetFolder
    hoverExpandTimer = setTimeout(() => {
      onExpandFolder(targetFolder)
    }, 600)
  }
}

export function handleFolderDragLeave(e: React.DragEvent<HTMLElement>) {
  if (activeHoverEl === e.currentTarget && !e.currentTarget.contains(e.relatedTarget as Node | null)) {
    clearDropHighlight()
    clearHoverExpand()
  }
}

export function parseDropItems(e: React.DragEvent): FsItem[] {
  if (currentDragItems && currentDragItems.length > 0) return currentDragItems
  try {
    const raw = e.dataTransfer.getData('application/x-blossom-fs')
    if (raw) {
      const parsed = JSON.parse(raw)
      if (Array.isArray(parsed)) return parsed as FsItem[]
    }
  } catch {
    // ignore
  }
  return []
}
