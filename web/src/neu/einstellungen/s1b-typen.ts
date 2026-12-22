// Typen aus dem S1b-Vertrag (docs/neu/vertrag.md, „Sicherheit und Betrieb“). Stehen auch in api-typen.ts,
// sobald der Vertrags-PR gemergt ist; dann hier durch Importe von dort ersetzen.
import type { FieldId, Id, Ts } from '../api-typen.ts'

export interface ClientRights {
  client_id: Id
  name: string
  /** 0 = nie gespeichert, es gelten die Standardwerte. */
  version: number
  updated_at: Ts | null
  read: boolean
  save: boolean
  delete: boolean
  settings: boolean
  /** Je Workspace-ID die sichtbaren Felder; fehlt ein Workspace, sind dort alle sichtbar. */
  fields: Record<Id, FieldId[]>
  unassigned: boolean
}

/** `GET, PUT /clients/default/rights`: Vorlage für neue Agenten. */
export type DefaultRights = Omit<ClientRights, 'client_id' | 'name'>

export type ClientRightsUpdate = Omit<ClientRights, 'client_id' | 'name' | 'updated_at' | 'version'> & { version?: number }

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

export interface SettingsChange {
  version: number
  at: Ts
  author: { kind: 'user' | 'agent'; name: string | null }
  changes: { key: string; old: unknown; new: unknown }[]
  undo_of: number | null
  undone_by: number | null
}

export interface Font {
  id: Id
  name: string
  format: 'woff2' | 'woff' | 'ttf' | 'otf'
  size: number
  created_at: Ts
  url: string
  /** Wert für `ui.fonts.*`. */
  value: `upload:${string}`
}
