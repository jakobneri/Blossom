// Antworten der vorhandenen Endpunkte, die Teil 2 liest (siehe web/src/api.ts der alten Oberfläche).
import type { Id, Ts } from '../api-typen.ts'

export interface BackupStatus {
  restic: boolean
  rclone: boolean
  drive_available: boolean
  drive_connected: boolean
  drive_account?: string | null
  password_set: boolean
  running: boolean
  repository: string
  last?: { at: Ts; ok: boolean; message: string; last_ok_at?: Ts | null; reconnect?: boolean } | null
}

export interface ScheduleSlot {
  enabled: boolean
  every: 'daily' | 'weekly'
  /** 0 = Montag bis 6 = Sonntag */
  weekday: number
  /** Minuten seit Mitternacht, Ortszeit */
  minute: number
}

export interface Schedules {
  backup: ScheduleSlot
  update: ScheduleSlot
  /** Ortszeit gegenüber UTC, vom Browser beim Speichern */
  utc_offset_min: number
}

export interface ImportReport {
  dry_run: boolean
  total: number
  create: number
  update: number
  unchanged: number
  local_edit: number
  /** Hier gelöscht, bleibt gelöscht */
  local_delete: number
  failed: number
  /** Fortschritt, solange der Auftrag läuft */
  done: number
  errors: string[]
}

export interface ImportJob {
  id: Id
  status: 'running' | 'done' | 'failed'
  report: ImportReport | null
  error: string | null
}

export interface Knowledge {
  id: Id
  content: string
  version: number
  valid_to?: Ts | null
  updated_at: Ts
}

export interface Pair {
  a: Knowledge
  b: Knowledge
  similarity: number
}

export interface Maintenance {
  possible_duplicates: { items: Pair[]; total: number }
  possible_conflicts: { items: Pair[]; total: number }
  expired: { items: Knowledge[]; total: number }
}

export type Role = 'guest' | 'member' | 'admin' | 'owner'

export interface Workspace {
  id: Id
  kind: 'personal' | 'team'
  name: string
  role: Role
}

export interface Member {
  user_id: Id
  email: string
  name?: string | null
  role: Role
}

export interface Stats {
  overview: { requests: number; searches: number; p95_ms: number }
  search: { count: number; zero_hit_rate: number }
  embed: { max_rss_bytes?: number | null }
  growth: { notes: number; knowledge: number; entities: number }
}
