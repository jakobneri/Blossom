// Aufrufe für Agenten, Verlauf und Schriften. Im Dev-Server mit `?mock=1` antwortet mock-s1b.ts.
import type { Page } from '../api-typen.ts'
import { ApiError, request } from '../kern/api.ts'
import type { Client, ClientRights, ClientRightsUpdate, DefaultRights, Font, SettingsChange, WorkspaceRef } from './s1b-typen.ts'

export const mocked = () => import.meta.env.DEV && sessionStorage.getItem('neu_mock') === '1'
const mock = () => import('./mock-s1b.ts')

export async function listAgents(): Promise<Client[]> {
  const all = mocked() ? await (await mock()).clients() : await request<Client[]>('GET', '/clients')
  return all.filter((c) => c.kind === 'agent')
}

export async function getRights(id: string): Promise<ClientRights> {
  return mocked() ? (await mock()).getRights(id) : request('GET', `/clients/${id}/rights`)
}

export async function putRights(id: string, body: ClientRightsUpdate): Promise<ClientRights> {
  return mocked() ? (await mock()).putRights(id, body) : request('PUT', `/clients/${id}/rights`, body)
}

export async function getDefaultRights(): Promise<DefaultRights> {
  return mocked() ? (await mock()).getRights('default') : request('GET', '/clients/default/rights')
}

export async function putDefaultRights(body: ClientRightsUpdate): Promise<DefaultRights> {
  return mocked() ? (await mock()).putRights('default', body) : request('PUT', '/clients/default/rights', body)
}

/** Der persönliche Workspace trägt die ID des Nutzers; nur er ist hier einstellbar. */
export async function personalWorkspace(): Promise<string | null> {
  const all = mocked() ? await (await mock()).workspaces() : await request<WorkspaceRef[]>('GET', '/workspaces')
  return all.find((w) => w.kind === 'personal')?.id ?? null
}

export async function history(): Promise<SettingsChange[]> {
  return (mocked() ? await (await mock()).history() : (await request<Page<SettingsChange>>('GET', '/settings/history')).items)
}

export async function undo(version: number): Promise<void> {
  if (mocked()) return (await mock()).undo(version)
  await request('POST', `/settings/history/${version}/undo`)
}

export async function listFonts(): Promise<Font[]> {
  return mocked() ? (await mock()).fonts() : (await request<Page<Font>>('GET', '/fonts')).items
}

export async function removeFont(id: string): Promise<void> {
  if (mocked()) return (await mock()).removeFont(id)
  await request('DELETE', `/fonts/${id}`)
}

/** `POST /fonts` ist multipart, `request()` schickt nur JSON. Das CSRF-Token holt `request()` mit; hier genügt der Cookie-Weg des Servers. */
export async function uploadFont(file: File, name: string): Promise<Font> {
  if (mocked()) return (await mock()).uploadFont(file, name)
  const form = new FormData()
  form.append('file', file)
  if (name) form.append('name', name)
  const token = (await request<{ csrf_token: string }>('GET', '/session')).csrf_token
  let res: Response
  try {
    res = await fetch('/api/v1/fonts', { method: 'POST', body: form, headers: { 'X-CSRF-Token': token }, credentials: 'same-origin' })
  } catch {
    throw new ApiError(0, {})
  }
  const data: unknown = await res.json().catch(() => ({}))
  if (!res.ok) throw new ApiError(res.status, data as never)
  return data as Font
}

export const fontUrl = (id: string) => `/api/v1/fonts/${id}/file`
