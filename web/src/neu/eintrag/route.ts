import type { EntryRef, Id } from '../api-typen.ts'

/** Wo man ist: Start (`field` null), ein Feld, darin ein Thema oder ein Eintrag. */
export interface Route {
  field: string | null
  topic: Id | null
  entry: EntryRef | null
  /** Suchleiste offen (nur bei `field` null). */
  search?: boolean
}

export const START: Route = { field: null, topic: null, entry: null }
