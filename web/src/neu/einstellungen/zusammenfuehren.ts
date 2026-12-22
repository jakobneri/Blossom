// Ablauf beim Wiederherstellen: Der Server führt im Hintergrund zusammen, hier steht das Warten darauf und was dabei herauskam.
import { ApiError, errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { importBackup, importJob } from './netz2.ts'
import type { ImportJob, ImportReport } from './s2-typen.ts'

/** Grenze des Servers für `POST /import/backup`. */
const MAX_FILE = 128 * 1024 * 1024
const POLL_MS = 1000

/** Prüflauf, schreibt nichts. Zu große Dateien gehen gar nicht erst zum Server. */
export async function previewImport(file: File): Promise<ImportReport> {
  if (file.size > MAX_FILE) throw new ApiError(413, {})
  return importBackup<ImportReport>(file, true)
}

export const canMerge = (r: ImportReport) => r.create + r.update > 0

/** Was nicht übernommen wird und warum, als Sätze. */
export function leftOut(r: ImportReport): string[] {
  return [
    r.local_edit > 0 && text('einstellungen.backup.local_edit', { count: r.local_edit }),
    r.local_delete > 0 && text('einstellungen.backup.local_delete', { count: r.local_delete }),
    r.failed > 0 && text('einstellungen.backup.not_readable', { count: r.failed }),
  ].filter((line): line is string => Boolean(line))
}

/** Fragt den Auftrag ab, bis er fertig ist. `active` beendet das Warten, der Server arbeitet trotzdem weiter. */
export async function waitForImport(job: ImportJob, onProgress: (job: ImportJob) => void, active: () => boolean): Promise<ImportJob> {
  let current = job
  while (current.status === 'running' && active()) {
    onProgress(current)
    await new Promise((resolve) => setTimeout(resolve, POLL_MS))
    current = await importJob(job.id)
  }
  return current
}

export function importError(error: unknown): string {
  const action = text('einstellungen.backup.restoring')
  if (error instanceof ApiError && error.status === 422) return text('kern.failed', { action, reason: text('einstellungen.backup.err.file') })
  if (error instanceof ApiError && error.status === 413) return text('kern.failed', { action, reason: text('einstellungen.backup.err.large') })
  return errorText(action, error)
}
