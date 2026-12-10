export type FsItem =
  | { kind: 'folder'; path: string; name?: string; notesTotal?: number }
  | { kind: 'note'; id: string; title: string; path: string; version?: number }

export function itemKey(item: FsItem): string {
  return item.kind === 'folder' ? `folder:${item.path}` : `note:${item.id}`
}

export function folderOf(path: string): string {
  const i = path.lastIndexOf('/')
  return i < 0 ? '' : path.slice(0, i)
}

export function baseName(path: string): string {
  const i = path.lastIndexOf('/')
  return i < 0 ? path : path.slice(i + 1)
}

export function joinFolder(parent: string, name: string): string {
  return parent ? `${parent}/${name}` : name
}

const collator = new Intl.Collator('de', { numeric: true, sensitivity: 'base' })

export function naturalCompare(a: string, b: string): number {
  return collator.compare(a, b)
}

/** Prüft, ob `targetFolder` ein gültiges Verschiebeziel für alle `items` ist. */
export function isValidDropTarget(items: readonly FsItem[], targetFolder: string): boolean {
  if (items.length === 0) return false
  for (const item of items) {
    if (item.kind === 'folder') {
      if (targetFolder === item.path || targetFolder.startsWith(`${item.path}/`)) {
        return false
      }
    }
  }
  // Wenn alle Elemente schon direkt im Zielordner liegen, gibt es nichts zu verschieben.
  const allAlreadyThere = items.every((item) => folderOf(item.path) === targetFolder)
  return !allAlreadyThere
}

/** Prüft, ob eine einzelne Folder-Verschiebung in `targetFolder` erlaubt ist (nur Unterbaum-Prüfung). */
export function isFolderMoveForbidden(folderPath: string, targetFolder: string): boolean {
  return targetFolder === folderPath || targetFolder.startsWith(`${folderPath}/`)
}
