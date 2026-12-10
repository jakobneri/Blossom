import { api, type Id, type Knowledge, type Note, type Revision, type Ts } from './api.ts'
import { t } from './i18n.tsx'

async function restoreLatestActive<T extends { deleted_at?: Ts | null }>(
  id: Id,
  currentVersion: number,
  loadRevisions: (id: Id) => Promise<Revision<T>[]>,
  restore: (id: Id, rev: number, version: number) => Promise<T>,
): Promise<T> {
  const revisions = await loadRevisions(id)
  const target = revisions
    .filter((r) => r.snapshot.deleted_at == null)
    .sort((a, b) => b.version - a.version)[0]
  if (!target) {
    throw new Error(t('trash.noRestorableVersion'))
  }
  return restore(id, target.version, currentVersion)
}

/** Stellt eine gelöschte Notiz über ihre neueste nicht-gelöschte Revision wieder her. */
export function restoreDeletedNote(id: Id, currentVersion: number): Promise<Note> {
  return restoreLatestActive(id, currentVersion, api.noteRevisions, api.restoreNote)
}

/** Stellt gelöschtes Agent-Wissen über seine neueste nicht-gelöschte Revision wieder her. */
export function restoreDeletedKnowledge(id: Id, currentVersion: number): Promise<Knowledge> {
  return restoreLatestActive(id, currentVersion, api.knowledgeRevisions, api.restoreKnowledge)
}
