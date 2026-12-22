// Erfundene Daten für Sichern, Pflege, Team und Statistik, nur im Dev-Server.
import type { BackupStatus, ImportJob, ImportReport, Maintenance, Member, Role, Schedules, Stats, Workspace } from './s2-typen.ts'

const NOW = Date.now()
let schedules: Schedules = {
  backup: { enabled: true, every: 'daily', weekday: 0, minute: 240 },
  update: { enabled: false, every: 'weekly', weekday: 6, minute: 180 },
  utc_offset_min: 60,
}
// `?sicherung=neu` zeigt den Zustand vor der Einrichtung.
const fresh = new URLSearchParams(location.search).get('sicherung') === 'neu'
let last: BackupStatus['last'] = fresh ? null : { at: NOW - 6 * 3600_000, ok: true, message: 'ok', last_ok_at: NOW - 6 * 3600_000 }
let connected = !fresh
let passwordSet = !fresh
export const backup = async (): Promise<BackupStatus> => ({
  restic: true,
  rclone: true,
  drive_available: true,
  drive_connected: connected,
  drive_account: connected ? 'konto@example.org' : null,
  password_set: passwordSet,
  running: false,
  repository: 'drive',
  last,
})
export const run = async () => {
  last = { at: Date.now(), ok: true, message: 'ok', last_ok_at: Date.now() }
}
export const setPassword = async () => {
  passwordSet = true
  return backup()
}
export const disconnect = async () => {
  connected = false
  return backup()
}
export const schedule = async () => schedules
export const saveSchedule = async (s: Schedules) => (schedules = s)
const report = (dry_run: boolean, done: number): ImportReport => ({
  dry_run, total: 41, create: 3, update: 5, unchanged: 30, local_edit: 2, local_delete: 1, failed: 0, done, errors: [],
})
export async function importBackup(_file: File, dryRun: boolean): Promise<ImportReport | ImportJob> {
  return dryRun ? report(true, 0) : { id: 'job-1', status: 'running', report: report(false, 20), error: null }
}
export const importJob = async (): Promise<ImportJob> => ({ id: 'job-1', status: 'done', report: report(false, 41), error: null })

let gone = new Set<string>()
const kn = (id: string, content: string) => ({ id, content, version: 1, updated_at: NOW - 86400_000 })
const all: Maintenance = {
  possible_duplicates: { total: 1, items: [{ similarity: 0.94, a: kn('d1', 'Der Server startet nach dem Update neu.'), b: kn('d2', 'Nach einem Update startet der Server neu.') }] },
  possible_conflicts: { total: 1, items: [{ similarity: 0.82, a: kn('c1', 'Die Sicherung läuft um 4 Uhr.'), b: { ...kn('c2', 'Die Sicherung läuft um 3 Uhr.'), updated_at: NOW } }] },
  expired: { total: 1, items: [{ ...kn('e1', 'Das Netz hat die Adresse A.'), valid_to: NOW - 1000 }] },
}
export const maintenance = async (): Promise<Maintenance> => ({
  possible_duplicates: { total: 0, items: all.possible_duplicates.items.filter((p) => !gone.has(p.a.id) && !gone.has(p.b.id)) },
  possible_conflicts: { total: 0, items: all.possible_conflicts.items.filter((p) => !gone.has(p.a.id) && !gone.has(p.b.id)) },
  expired: { total: 0, items: all.expired.items.filter((k) => !gone.has(k.id)) },
})
export const drop = async (id: string) => {
  gone = new Set([...gone, id])
}

let team: Member[] = [
  { user_id: 'u1', email: 'du@example.org', name: 'Du', role: 'owner' },
  { user_id: 'u2', email: 'kollegin@example.org', name: null, role: 'member' },
]
export const workspaces = async (): Promise<Workspace[]> => [
  { id: 'u1', kind: 'personal', name: 'Persönlich', role: 'owner' },
  { id: 't1', kind: 'team', name: 'Werkstatt', role: 'owner' },
]
export const members = async () => team
export const setMember = async (email: string, role: Role) => {
  team = [...team.filter((m) => m.email !== email), { user_id: email, email, name: null, role }]
}
export const removeMember = async (userId: string) => {
  team = team.filter((m) => m.user_id !== userId)
}

export const stats = async (): Promise<Stats> => ({
  overview: { requests: 1200, searches: 85, p95_ms: 40 },
  search: { count: 85, zero_hit_rate: 0.06 },
  embed: { max_rss_bytes: 180 * 1048576 },
  growth: { notes: 62, knowledge: 120, entities: 40 },
})
