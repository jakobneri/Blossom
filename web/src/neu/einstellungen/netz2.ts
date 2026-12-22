// Aufrufe für Sichern, Pflege, Team und Statistik. Im Dev-Server mit `?mock=1` antwortet mock2.ts.
import { ApiError, request } from '../kern/api.ts'
import { mocked } from './netz.ts'
import type { BackupStatus, ImportJob, ImportReport, Maintenance, Member, Role, Schedules, Stats, Workspace } from './s2-typen.ts'

const mock = () => import('./mock2.ts')

export const backupStatus = async (): Promise<BackupStatus> => (mocked() ? (await mock()).backup() : request('GET', '/backup'))
export const backupRun = async (): Promise<void> => {
  if (mocked()) return (await mock()).run()
  await request('POST', '/backup/run')
}
/** Das Passwort geht nur in diese eine Anfrage; angezeigt, gespeichert oder geloggt wird es nirgends. */
export const setBackupPassword = async (password: string): Promise<BackupStatus> =>
  mocked() ? (await mock()).setPassword() : request('POST', '/backup/password', { password })
export const disconnectDrive = async (): Promise<BackupStatus> => (mocked() ? (await mock()).disconnect() : request('DELETE', '/backup/drive'))
/** Start der Google-Einwilligung, eine Seite des Servers (kein API-Aufruf). */
export const DRIVE_CONSENT = '/oauth/google/backup'
export const getSchedule = async (): Promise<Schedules> => (mocked() ? (await mock()).schedule() : request('GET', '/schedule'))
export const putSchedule = async (s: Schedules): Promise<Schedules> => (mocked() ? (await mock()).saveSchedule(s) : request('PUT', '/schedule', s))

/** Rohe Datei hochladen (Backup-Snapshot); `request()` kann nur JSON. */
export async function importBackup<T extends ImportReport | ImportJob>(file: File, dryRun: boolean): Promise<T> {
  if (mocked()) return (await mock()).importBackup(file, dryRun) as Promise<T>
  const token = (await request<{ csrf_token: string }>('GET', '/session')).csrf_token
  let res: Response
  try {
    res = await fetch(`/api/v1/import/backup?dry_run=${dryRun}&folder=`, {
      method: 'POST',
      body: file,
      headers: { 'Content-Type': 'application/octet-stream', 'X-CSRF-Token': token, Accept: 'application/json' },
      credentials: 'same-origin',
    })
  } catch {
    throw new ApiError(0, {})
  }
  const data: unknown = await res.json().catch(() => ({}))
  if (!res.ok) throw new ApiError(res.status, data as never)
  return data as T
}

/** Stand eines laufenden Imports. */
export const importJob = async (id: string): Promise<ImportJob> => (mocked() ? (await mock()).importJob() : request('GET', `/import/${id}`))

export const maintenance = async (): Promise<Maintenance> => (mocked() ? (await mock()).maintenance() : request('GET', '/maintenance'))
export const keepOnly = async (loser: { id: string; version: number }): Promise<void> => {
  if (mocked()) return (await mock()).drop(loser.id)
  await request('DELETE', `/knowledge/${loser.id}?version=${loser.version}`)
}
export const expire = async (k: { id: string; version: number }): Promise<void> => {
  if (mocked()) return (await mock()).drop(k.id)
  await request('PATCH', `/knowledge/${k.id}`, { valid_to: Date.now(), version: k.version })
}
export const revive = async (k: { id: string; version: number }): Promise<void> => {
  if (mocked()) return (await mock()).drop(k.id)
  await request('PATCH', `/knowledge/${k.id}`, { valid_to: null, version: k.version })
}

export const workspaces = async (): Promise<Workspace[]> => (mocked() ? (await mock()).workspaces() : request('GET', '/workspaces'))
export const members = async (id: string): Promise<Member[]> => (mocked() ? (await mock()).members() : request('GET', `/workspaces/${id}/members`))
export const setMember = async (id: string, email: string, role: Role): Promise<void> => {
  if (mocked()) return (await mock()).setMember(email, role)
  await request('PUT', `/workspaces/${id}/members`, { email, role })
}
export const removeMember = async (id: string, userId: string): Promise<void> => {
  if (mocked()) return (await mock()).removeMember(userId)
  await request('DELETE', `/workspaces/${id}/members/${userId}`)
}

export const stats = async (): Promise<Stats> => (mocked() ? (await mock()).stats() : request('GET', '/stats?days=30'))
