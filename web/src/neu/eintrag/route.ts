import type { AssignRequest, EntryRef, EntrySummary, Id, NewRule, Suggestion } from '../api-typen.ts'
import type { Pick as TargetPick } from '../felder/ziele.ts'

/** Wo man ist: Start (`field` null), ein Feld, darin ein Thema oder ein Eintrag. */
export interface Route {
  field: string | null
  topic: Id | null
  entry: EntryRef | null
  /** Suchleiste offen (nur bei `field` null). */
  search?: boolean
  /** Was in der Suchleiste stand, damit „Zurück“ die Treffer wieder zeigt. */
  query?: string
  /** Ein Ziel wird gewählt (nur bei `field` null). */
  pick?: TargetPick
  /** Nicht zugeordnete Einträge: die Liste, mit `entry` einer davon (nur bei `field` null). */
  loose?: boolean
  /** Code aus der Suche (nur bei `field` null). */
  code?: CodeRoute
}

/** Eine Stelle (`key`) oder die Liste zu einem Wort (`query`). */
export interface CodeRoute {
  graph?: Id
  key?: string
  query?: string
}

/** Was man über einen Eintrag wissen muss, um ihn zuzuordnen. */
export type Movable = Pick<EntrySummary, 'kind' | 'id' | 'version' | 'title' | 'placement'>

/** Rückmeldung nach Speichern oder Zuordnen; steht auf der Seite, bis man weitergeht. */
export type Notice =
  | { kind: 'saved'; entry: Movable; others: Suggestion[] }
  /** `place` fehlt, wenn man schon am Ziel steht; `null`: mehrere Ziele auf einmal. */
  | { kind: 'moved'; count: number; undo: AssignRequest; offer: NewRule | null; place?: string | null }
  | { kind: 'undone' }
  | { kind: 'rule'; word: string; place?: string | null }
  | { kind: 'failed'; message: string }

export const START: Route = { field: null, topic: null, entry: null }
