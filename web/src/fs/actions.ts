import { ApiError, api, type FolderEntry, type Id, type Note, type NoteSummary } from '../api.ts'
import type { ToastItem } from '../components/Toast.tsx'
import { restoreDeletedNote } from '../trash.ts'
import { baseName, folderOf, isFolderMoveForbidden, joinFolder, type FsItem } from './types.ts'

export interface ActionContext {
  pushToast: (toast: Omit<ToastItem, 'id'>) => void
  onTreeChanged: () => void
  onFolderRenamed?: (fromPath: string, toPath: string) => void
  onFolderRemoved?: (path: string) => void
  onNoteRemoved?: (note: Note) => void
}

const UNDO_TOAST_MS = 8000

function showActionError(ctx: ActionContext, prefix: string, err: unknown) {
  if (err instanceof ApiError && err.status === 409) {
    ctx.pushToast({
      text: `${prefix}: Konflikt (inzwischen geändert).`,
      tone: 'warn',
      durationMs: 6000,
    })
  } else {
    ctx.pushToast({
      text: `${prefix}: ${err instanceof Error ? err.message : String(err)}`,
      tone: 'error',
      durationMs: 6000,
    })
  }
}

async function listAllNotesUnder(folder: string): Promise<NoteSummary[]> {
  const all: NoteSummary[] = []
  let offset = 0
  while (true) {
    const page = await api.notes({ folder, recursive: true, limit: 1000, offset })
    all.push(...page)
    if (page.length < 1000) break
    offset += page.length
  }
  return all
}

/** Ermittelt die Anzahl der Notizen (und ob Unterordner existieren) für die Lösch-Bestätigung. */
export async function inspectFolderForDelete(
  path: string,
  knownEntries?: readonly FolderEntry[],
): Promise<{ notesCount: number; hasSubfolders: boolean }> {
  const entries = knownEntries ?? (await api.folders().catch(() => [] as FolderEntry[]))
  const entry = entries.find((e) => e.path === path)
  const hasSubfolders = entries.some((e) => e.path.startsWith(`${path}/`))
  if (entry) {
    return { notesCount: entry.notes_total, hasSubfolders }
  }
  const listing = await api.folder(path).catch(() => null)
  if (listing) {
    const notesCount =
      listing.notes.length + listing.folders.reduce((sum, f) => sum + f.notes_total, 0)
    return { notesCount, hasSubfolders: listing.folders.length > 0 }
  }
  return { notesCount: 0, hasSubfolders }
}

/** Legt eine neue Notiz im gewünschten Ordner an (leer = Wurzel) und bietet Rückgängig. */
export async function createNote(
  ctx: ActionContext,
  opts: { folder: string; title?: string; body_md?: string; tags?: string[] },
): Promise<Note> {
  const title = opts.title?.trim() || 'Neue Notiz'
  const path = opts.folder ? `${opts.folder}/` : '/'
  const created = await api.createNote({
    title,
    path,
    body_md: opts.body_md,
    tags: opts.tags,
  })
  ctx.onTreeChanged()
  ctx.pushToast({
    text: `Notiz „${created.title}“ erstellt`,
    actionLabel: 'Rückgängig',
    durationMs: UNDO_TOAST_MS,
    onAction: async () => {
      try {
        const deleted = await api.deleteNote(created.id, created.version)
        ctx.onTreeChanged()
        ctx.onNoteRemoved?.(deleted)
        ctx.pushToast({ text: `Erstellen rückgängig: „${created.title}“`, tone: 'ok', durationMs: 4000 })
      } catch (e) {
        showActionError(ctx, 'Rückgängig fehlgeschlagen', e)
      }
    },
  })
  return created
}

/** Dupliziert eine bestehende Notiz im selben Ordner mit Rückgängig. */
export async function duplicateNote(ctx: ActionContext, id: Id): Promise<Note> {
  const orig = await api.note(id)
  const folder = folderOf(orig.path)
  const title = `${orig.title} (Kopie)`
  const path = folder ? `${folder}/` : '/'
  const copy = await api.createNote({
    title,
    path,
    body_md: orig.body_md,
    tags: orig.tags,
  })
  ctx.onTreeChanged()
  ctx.pushToast({
    text: `Notiz „${copy.title}“ dupliziert`,
    actionLabel: 'Rückgängig',
    durationMs: UNDO_TOAST_MS,
    onAction: async () => {
      try {
        const deleted = await api.deleteNote(copy.id, copy.version)
        ctx.onTreeChanged()
        ctx.onNoteRemoved?.(deleted)
        ctx.pushToast({ text: `Duplizieren rückgängig: „${copy.title}“`, tone: 'ok', durationMs: 4000 })
      } catch (e) {
        showActionError(ctx, 'Rückgängig fehlgeschlagen', e)
      }
    },
  })
  return copy
}

/** Legt einen Ordner an und bietet Rückgängig (löscht leeren Ordner). */
export async function createFolder(
  ctx: ActionContext,
  parentFolder: string,
  name: string,
): Promise<string> {
  const clean = name.trim()
  if (!clean) throw new Error('Ordnername darf nicht leer sein.')
  if (clean.includes('/') || clean.includes('\\') || clean === '.' || clean === '..') {
    throw new Error('Ungültiger Ordnername.')
  }
  const fullPath = joinFolder(parentFolder, clean)
  const existing = await api.folders().catch(() => [] as FolderEntry[])
  if (existing.some((f) => f.path === fullPath)) {
    throw new ApiError(409, 'conflict', `Ordner „${clean}“ existiert bereits.`)
  }
  const createdPath = await api.createFolder(fullPath)
  ctx.onTreeChanged()
  ctx.pushToast({
    text: `Ordner „${clean}“ erstellt`,
    actionLabel: 'Rückgängig',
    durationMs: UNDO_TOAST_MS,
    onAction: async () => {
      try {
        await api.deleteFolder(createdPath, false)
        ctx.onTreeChanged()
        ctx.onFolderRemoved?.(createdPath)
        ctx.pushToast({ text: `Ordner „${clean}“ entfernt`, tone: 'ok', durationMs: 4000 })
      } catch (e) {
        showActionError(ctx, 'Rückgängig fehlgeschlagen', e)
      }
    },
  })
  return createdPath
}

/** Benennt eine Notiz (Titel + Dateiname) oder einen Ordner um, mit Rückgängig. */
export async function rename(
  ctx: ActionContext,
  item: FsItem,
  newName: string,
): Promise<Note | string | null> {
  const clean = newName.trim()
  if (!clean) throw new Error('Name darf nicht leer sein.')

  if (item.kind === 'note') {
    if (clean === item.title) return null
    const oldTitle = item.title
    const updated = await api.renameNote(item.id, clean, item.version)
    ctx.onTreeChanged()
    ctx.pushToast({
      text: `Umbenannt in „${updated.title}“`,
      actionLabel: 'Rückgängig',
      durationMs: UNDO_TOAST_MS,
      onAction: async () => {
        try {
          await api.renameNote(updated.id, oldTitle, updated.version)
          ctx.onTreeChanged()
          ctx.pushToast({ text: `Umbenannt zurück zu „${oldTitle}“`, tone: 'ok', durationMs: 4000 })
        } catch (e) {
          showActionError(ctx, 'Rückgängig fehlgeschlagen', e)
        }
      },
    })
    return updated
  }

  if (clean.includes('/') || clean.includes('\\') || clean === '.' || clean === '..') {
    throw new Error('Ungültiger Ordnername.')
  }
  const parent = folderOf(item.path)
  const newPath = joinFolder(parent, clean)
  if (newPath === item.path) return null
  const existing = await api.folders().catch(() => [] as FolderEntry[])
  if (existing.some((f) => f.path === newPath)) {
    throw new ApiError(409, 'conflict', `Ordner „${clean}“ existiert bereits.`)
  }
  const res = await api.moveFolder(item.path, newPath)
  ctx.onTreeChanged()
  ctx.onFolderRenamed?.(item.path, res.path)
  const oldPath = item.path
  ctx.pushToast({
    text: `Ordner umbenannt in „${clean}“`,
    actionLabel: 'Rückgängig',
    durationMs: UNDO_TOAST_MS,
    onAction: async () => {
      try {
        await api.moveFolder(res.path, oldPath)
        ctx.onTreeChanged()
        ctx.onFolderRenamed?.(res.path, oldPath)
        ctx.pushToast({
          text: `Umbenannt zurück zu „${baseName(oldPath)}“`,
          tone: 'ok',
          durationMs: 4000,
        })
      } catch (e) {
        showActionError(ctx, 'Rückgängig fehlgeschlagen', e)
      }
    },
  })
  return res.path
}

/** Verschiebt eine oder mehrere Notizen/Ordner in `targetFolder` (leer = Wurzel), mit Rückgängig. */
export async function moveTo(
  ctx: ActionContext,
  rawItems: readonly FsItem[],
  targetFolder: string,
): Promise<void> {
  const folderSet = new Set(
    rawItems.filter((i): i is Extract<FsItem, { kind: 'folder' }> => i.kind === 'folder').map((i) => i.path),
  )

  // Verschachtelte Elemente weglassen, wenn ein übergeordneter Ordner bereits verschoben wird.
  const hasSelectedAncestor = (path: string, ownFolderPath?: string) => {
    let cur = ownFolderPath ?? folderOf(path)
    while (cur) {
      if (folderSet.has(cur)) return true
      cur = folderOf(cur)
    }
    return false
  }

  const foldersToMove = rawItems
    .filter((i): i is Extract<FsItem, { kind: 'folder' }> => i.kind === 'folder')
    .filter((f) => !hasSelectedAncestor(f.path, folderOf(f.path)))
    .filter((f) => folderOf(f.path) !== targetFolder)

  for (const f of foldersToMove) {
    if (isFolderMoveForbidden(f.path, targetFolder)) {
      throw new ApiError(422, 'validation', 'Ordner kann nicht in sich selbst verschoben werden.')
    }
  }

  const notesToMove = rawItems
    .filter((i): i is Extract<FsItem, { kind: 'note' }> => i.kind === 'note')
    .filter((n) => !hasSelectedAncestor(n.path))
    .filter((n) => folderOf(n.path) !== targetFolder)

  if (foldersToMove.length === 0 && notesToMove.length === 0) return

  // Ausgangsorte für Rückgängig merken.
  const notesByOrigin = new Map<string, string[]>()
  for (const n of notesToMove) {
    const orig = folderOf(n.path)
    const arr = notesByOrigin.get(orig) ?? []
    arr.push(n.id)
    notesByOrigin.set(orig, arr)
  }

  const movedFolders: { from: string; to: string }[] = []

  if (notesToMove.length > 0) {
    await api.moveNotes(
      notesToMove.map((n) => n.id),
      targetFolder,
    )
  }
  for (const f of foldersToMove) {
    const wanted = joinFolder(targetFolder, baseName(f.path))
    const res = await api.moveFolder(f.path, wanted)
    movedFolders.push({ from: f.path, to: res.path })
    ctx.onFolderRenamed?.(f.path, res.path)
  }

  ctx.onTreeChanged()

  const totalCount = notesToMove.length + movedFolders.length
  const targetLabel = targetFolder || 'Alle Ordner'
  const text =
    totalCount === 1
      ? movedFolders.length === 1
        ? `Ordner nach „${targetLabel}“ verschoben`
        : `Notiz nach „${targetLabel}“ verschoben`
      : `${totalCount} Elemente nach „${targetLabel}“ verschoben`

  ctx.pushToast({
    text,
    actionLabel: 'Rückgängig',
    durationMs: UNDO_TOAST_MS,
    onAction: async () => {
      try {
        for (const mf of [...movedFolders].reverse()) {
          await api.moveFolder(mf.to, mf.from)
          ctx.onFolderRenamed?.(mf.to, mf.from)
        }
        for (const [originFolder, ids] of notesByOrigin.entries()) {
          await api.moveNotes(ids, originFolder)
        }
        ctx.onTreeChanged()
        ctx.pushToast({ text: 'Verschieben rückgängig gemacht', tone: 'ok', durationMs: 4000 })
      } catch (e) {
        showActionError(ctx, 'Rückgängig fehlgeschlagen', e)
      }
    },
  })
}

/** Löscht Notizen und/oder Ordner samt Inhalt (in den Papierkorb) mit Rückgängig. */
export async function remove(ctx: ActionContext, rawItems: readonly FsItem[]): Promise<void> {
  if (rawItems.length === 0) return

  const folderSet = new Set(
    rawItems.filter((i): i is Extract<FsItem, { kind: 'folder' }> => i.kind === 'folder').map((i) => i.path),
  )
  const hasSelectedAncestor = (path: string, ownParent?: string) => {
    let cur = ownParent ?? folderOf(path)
    while (cur) {
      if (folderSet.has(cur)) return true
      cur = folderOf(cur)
    }
    return false
  }

  const foldersToDelete = rawItems
    .filter((i): i is Extract<FsItem, { kind: 'folder' }> => i.kind === 'folder')
    .filter((f) => !hasSelectedAncestor(f.path, folderOf(f.path)))

  const notesToDelete = rawItems
    .filter((i): i is Extract<FsItem, { kind: 'note' }> => i.kind === 'note')
    .filter((n) => !hasSelectedAncestor(n.path))

  const allFolderTree = foldersToDelete.length > 0 ? await api.folders().catch(() => [] as FolderEntry[]) : []
  const deletedNotesInfo: { id: string; version: number; path: string }[] = []
  const deletedEmptyFolders: string[] = []

  for (const f of foldersToDelete) {
    const notesInTree = await listAllNotesUnder(f.path)
    const subFolders = allFolderTree
      .filter((entry) => entry.path === f.path || entry.path.startsWith(`${f.path}/`))
      .map((entry) => entry.path)
    if (!subFolders.includes(f.path)) subFolders.unshift(f.path)
    subFolders.sort((a, b) => a.length - b.length)
    deletedEmptyFolders.push(...subFolders)

    await api.deleteFolder(f.path, true)
    for (const n of notesInTree) {
      deletedNotesInfo.push({ id: n.id, version: n.version + 1, path: n.path })
    }
    ctx.onFolderRemoved?.(f.path)
  }

  const singleDeletedNotes: Note[] = []
  for (const n of notesToDelete) {
    const deleted = await api.deleteNote(n.id, n.version)
    singleDeletedNotes.push(deleted)
    deletedNotesInfo.push({ id: deleted.id, version: deleted.version, path: deleted.path })
    ctx.onNoteRemoved?.(deleted)
  }

  ctx.onTreeChanged()

  const totalItems = foldersToDelete.length + singleDeletedNotes.length
  let toastText = 'Gelöscht'
  if (totalItems === 1 && singleDeletedNotes.length === 1) {
    toastText = 'Notiz gelöscht'
  } else if (totalItems === 1 && foldersToDelete.length === 1) {
    toastText = `Ordner „${baseName(foldersToDelete[0].path)}“ gelöscht`
  } else {
    toastText = `${totalItems} Elemente gelöscht`
  }

  ctx.pushToast({
    text: toastText,
    actionLabel: 'Rückgängig',
    durationMs: UNDO_TOAST_MS,
    onAction: async () => {
      try {
        for (const folderPath of deletedEmptyFolders) {
          await api.createFolder(folderPath)
        }
        let lastRestored: Note | null = null
        for (const info of deletedNotesInfo) {
          let currentVersion = info.version
          try {
            const current = await api.note(info.id)
            currentVersion = current.version
          } catch {
            // Fallback auf bekannte erwartete Version nach Delete
          }
          lastRestored = await restoreDeletedNote(info.id, currentVersion)
        }
        ctx.onTreeChanged()
        ctx.pushToast({
          text:
            deletedNotesInfo.length === 1 && lastRestored
              ? `Wiederhergestellt: ${lastRestored.path}`
              : 'Löschen rückgängig gemacht',
          tone: 'ok',
          durationMs: 4000,
        })
      } catch (e) {
        showActionError(ctx, 'Wiederherstellen fehlgeschlagen', e)
      }
    },
  })
}
