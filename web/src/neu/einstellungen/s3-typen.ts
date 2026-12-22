// Antworten der vorhandenen Endpunkte für Import, Update und Protokoll (siehe web/src/api.ts der alten Oberfläche).
import type { Id, Ts } from '../api-typen.ts'
import type { ImportJob as Job, ImportReport as Report } from './s2-typen.ts'

export type ImportReport = Report & { knowledge?: number; attachments_skipped?: number; hidden_skipped?: number; unreadable_skipped?: number }
export type ImportJob = Omit<Job, 'report'> & { report: ImportReport | null }

export interface UpdateStatus {
  current: string
  check_enabled: boolean
  latest?: { version: string; url: string; notes: string } | null
  update_available: boolean
  checked_at?: Ts | null
  error?: string | null
  /** `manual`: Der Server kann sich nicht selbst aktualisieren. */
  mode: 'updater' | 'trigger' | 'manual'
  auto_last?: { at: Ts; message: string } | null
  docker: boolean
}

export interface AuditEntry {
  seq: number
  ts: Ts
  client_id?: Id | null
  action: string
  target: string
}
