// Aufrufe für Import, Server-Update und das Protokoll der Änderungen. Im Dev-Server mit `?mock=1` kommen erfundene Antworten.
import { ApiError, request } from '../kern/api.ts'
import { mocked } from './netz.ts'
import type { AuditEntry, ImportJob, ImportReport, UpdateStatus } from './s3-typen.ts'

const noReport = (dry_run: boolean, total = 0): ImportReport => ({
  dry_run, total, create: total, update: 0, unchanged: 0, local_edit: 0, local_delete: 0, failed: 0, done: total, errors: [],
})
const noJob = (): ImportJob => ({ id: 'job-3', status: 'done', report: noReport(false, 12), error: null })

/** Datei hochladen (Obsidian-ZIP); `request()` kann nur JSON. `dryRun` prüft nur. */
export async function importVault<T extends ImportReport | ImportJob>(file: File, folder: string, dryRun: boolean): Promise<T> {
  if (mocked()) return (dryRun ? noReport(true, 12) : noJob()) as T
  const token = (await request<{ csrf_token: string }>('GET', '/session')).csrf_token
  let res: Response
  try {
    res = await fetch(`/api/v1/import/vault?dry_run=${dryRun}&folder=${encodeURIComponent(folder)}`, {
      method: 'POST',
      body: file,
      headers: { 'Content-Type': 'application/zip', 'X-CSRF-Token': token, Accept: 'application/json' },
      credentials: 'same-origin',
    })
  } catch {
    throw new ApiError(0, {})
  }
  const data: unknown = await res.json().catch(() => ({}))
  if (!res.ok) throw new ApiError(res.status, data as never)
  return data as T
}

/** Der andere Server bekommt Adresse und Token nur in dieser einen Anfrage. */
export async function importServer<T extends ImportReport | ImportJob>(body: { url: string; token: string; folder: string }, dryRun: boolean): Promise<T> {
  if (mocked()) return (dryRun ? noReport(true, 30) : noJob()) as T
  return request<T>('POST', '/import/blossom', { ...body, dry_run: dryRun })
}

export const updateStatus = async (refresh = false): Promise<UpdateStatus> =>
  mocked()
    ? { current: '0.0.0', check_enabled: true, latest: { version: '0.0.1', url: 'https://example.org/notes', notes: '' }, update_available: true, checked_at: Date.now(), error: null, mode: 'updater', auto_last: null, docker: false }
    : request('GET', `/update${refresh ? '?refresh=true' : ''}`)
export const applyUpdate = async (): Promise<void> => {
  if (!mocked()) await request('POST', '/update/apply')
}

export const auditPage = async (before?: number): Promise<AuditEntry[]> =>
  mocked()
    ? [
        { seq: 3, ts: Date.now() - 600_000, client_id: 'a1', action: 'knowledge.create', target: 'Beispiel' },
        { seq: 2, ts: Date.now() - 3_600_000, client_id: null, action: 'settings.update', target: 'ui.fields' },
      ]
    : request('GET', `/audit?limit=50${before ? `&before=${before}` : ''}`)

/** Namen aller Zugänge (Browser, Apps, Agenten), um das Protokoll lesbar zu machen. */
export const clientNames = async (): Promise<Map<string, string>> => {
  const all = mocked() ? [{ id: 'a1', name: 'Agent' }] : await request<{ id: string; name: string }[]>('GET', '/clients')
  return new Map(all.map((c) => [c.id, c.name]))
}
