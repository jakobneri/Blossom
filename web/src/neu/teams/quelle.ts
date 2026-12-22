import type { FieldsResponse } from '../api-typen.ts'
import type { TeamQuelle, Workspace } from './typen.ts'

async function holen<T>(pfad: string, workspace?: string | null): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json' }
  if (workspace) headers['X-Workspace'] = workspace
  const res = await fetch(`/api/v1${pfad}`, { headers, credentials: 'same-origin' })
  if (!res.ok) throw new Error(`HTTP ${res.status}`)
  return (await res.json()) as T
}

/** Liest Workspaces und Felder je Workspace. Nur lesend, daher ohne CSRF-Token. */
export const teamQuelleLive: TeamQuelle = {
  workspaces: () => holen<Workspace[]>('/workspaces'),
  fields: (workspace) => holen<FieldsResponse>('/fields', workspace),
}
