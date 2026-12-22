import type { AssignRequest, EntryRef, EntrySummary, Id, NewRule, Suggestion } from '../api-typen.ts'
import type { Pick as TargetPick } from '../felder/ziele.ts'

/** Wo man ist: Start (`field` null), ein Feld, darin ein Thema oder ein Eintrag. */
export interface Route {
  field: string | null
  topic: Id | null
  entry: EntryRef | null
  /** Suchleiste offen (nur bei `field` null). */
  search?: boolean
  /** Ein Ziel wird gewählt (nur bei `field` null). */
  pick?: TargetPick
}

/** Was man über einen Eintrag wissen muss, um ihn zuzuordnen. */
export type Movable = Pick<EntrySummary, 'kind' | 'id' | 'version' | 'title' | 'placement'>

/** Rückmeldung nach Speichern oder Zuordnen; steht auf der Seite, bis man weitergeht. */
export type Notice =
  | { kind: 'saved'; entry: Movable; others: Suggestion[] }
  | { kind: 'moved'; count: number; undo: AssignRequest; offer: NewRule | null }
  | { kind: 'undone' }
  | { kind: 'rule'; word: string }
  | { kind: 'failed'; message: string }

export const START: Route = { field: null, topic: null, entry: null }
