import { api, type Id, type Note } from './api.ts'

/** Stellt eine gelöschte Notiz über ihre neueste nicht-gelöschte Revision wieder her. */
export async function restoreDeletedNote(id: Id, currentVersion: number): Promise<Note> {
  const revisions = await api.noteRevisions(id)
  const target = revisions
    .filter((r) => !r.snapshot.deleted_at)
    .sort((a, b) => b.version - a.version)[0]
  if (!target) {
    throw new Error('Keine wiederherstellbare Version gefunden.')
  }
  return api.restoreNote(id, target.version, currentVersion)
}
