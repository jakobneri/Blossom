import type { Workspace, WorkspaceRole } from '../../api.ts'
import type { FieldsResponse } from '../api-typen.ts'

export type { Workspace, WorkspaceRole }

/** Eine Zeile des Wechsels: Persönlich oder ein Team, mit dem Stand seiner Felder. */
export interface TeamZeile {
  /** `null` = Persönlich. */
  id: string | null
  name: string | null
  role: WorkspaceRole
  nurLesen: boolean
  felder: number
  eintraege: number
  neu: number
  /** Das Team hat noch keinen eigenen Satz Felder, es zeigt die Startfelder (vertrag.md, Abschnitt Später). */
  startfelder: boolean
}

export interface TeamQuelle {
  workspaces(): Promise<Workspace[]>
  /** Felder eines Workspaces; `null` = Persönlich. */
  fields(workspace: string | null): Promise<FieldsResponse>
}
