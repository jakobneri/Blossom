// Typen für Agenten, Verlauf und Schriften: der Vertrag steht in api-typen.ts, hier nur, was dort fehlt.
import type { Id, Ts } from '../api-typen.ts'

export type { ClientRights, ClientRightsUpdate, DefaultRights, Font, SettingsChange } from '../api-typen.ts'

export interface WorkspaceRef {
  id: Id
  kind: 'personal' | 'team'
  name: string
}

/** Antwort von `GET /clients` (heute schon vorhanden). */
export interface Client {
  id: Id
  name: string
  kind: 'web' | 'android' | 'agent'
  last_seen: Ts | string | null
}
