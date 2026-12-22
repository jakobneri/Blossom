// Erfundene Daten für Agenten, Verlauf und Schriften, nur im Dev-Server.
import { ApiError } from '../kern/api.ts'
import type { Client, ClientRights, ClientRightsUpdate, Font, SettingsChange, WorkspaceRef } from './s1b-typen.ts'

const NOW = Date.now()
const CLIENTS: Client[] = [
  { id: 'a1', name: 'Assistent A', kind: 'agent', last_seen: NOW - 4 * 60_000 },
  { id: 'a2', name: 'Assistent B', kind: 'agent', last_seen: NOW - 20 * 3600_000 },
  { id: 'w1', name: 'Browser', kind: 'web', last_seen: NOW },
]
const rights = new Map<string, ClientRights>()
let log: SettingsChange[] = [
  { version: 5, at: NOW - 3600_000, author: { kind: 'agent', name: 'Assistent A' }, changes: [{ key: 'ui.colors.calm', old: 100, new: 60 }], undo_of: null, undone_by: null, truncated: false },
  { version: 4, at: NOW - 7200_000, author: { kind: 'user', name: null }, changes: [{ key: 'ui.time.evening_from', old: '20:00', new: '19:30' }], undo_of: null, undone_by: null, truncated: false },
]
let uploads: Font[] = []

export const clients = async () => CLIENTS
export const workspaces = async (): Promise<WorkspaceRef[]> => [{ id: 'u1', kind: 'personal', name: 'Persönlich' }]

export async function getRights(id: string): Promise<ClientRights> {
  const client = CLIENTS.find((c) => c.id === id)
  return (
    rights.get(id) ?? { client_id: id, name: client?.name ?? id, version: 0, updated_at: null, read: true, save: true, delete: true, settings: true, fields: {}, unassigned: true }
  )
}

export async function putRights(id: string, body: ClientRightsUpdate): Promise<ClientRights> {
  const old = await getRights(id)
  if (body.version !== undefined && body.version !== old.version) throw new ApiError(409, { error: 'conflict', message: 'Version veraltet.' })
  const next = { ...old, ...body, version: old.version + 1, updated_at: Date.now() }
  rights.set(id, next)
  return next
}

export const history = async () => log

export async function undo(version: number): Promise<void> {
  const target = log.find((c) => c.version === version)
  if (!target || target.undone_by) throw new ApiError(409, { error: 'conflict', message: 'Schon zurückgenommen.' })
  const next = Math.max(...log.map((c) => c.version)) + 1
  log = [
    { version: next, at: Date.now(), author: { kind: 'user', name: null }, changes: target.changes.map((c) => ({ key: c.key, old: c.new, new: c.old })), undo_of: version, undone_by: null, truncated: false },
    ...log.map((c) => (c.version === version ? { ...c, undone_by: next } : c)),
  ]
}

export const fonts = async () => uploads
export async function removeFont(id: string) {
  uploads = uploads.filter((f) => f.id !== id)
}
export async function uploadFont(file: File, name: string): Promise<Font> {
  if (!/\.(woff2?|ttf|otf)$/i.test(file.name)) throw new ApiError(415, { error: 'unsupported_type', message: 'unsupported font type' } as never)
  if (file.size > 1_048_576) throw new ApiError(413, { error: 'too_large', message: 'too large', max_bytes: 1_048_576 } as never)
  const id = `mock-${uploads.length + 1}`
  const font: Font = { id, name: name || file.name.replace(/\.[^.]+$/, ''), format: 'woff2', size: file.size, created_at: Date.now(), url: '', value: `upload:${id}` }
  uploads = [...uploads, font]
  return font
}
