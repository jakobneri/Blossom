// Wege: Abläufe im Code in Alltagssprache (ADR 0027). Antworten von GET /wege.
import { request } from '../kern/api.ts'

export interface WegSummary {
  id: string
  title: string
  summary: string
  color: string
  graph: string
  steps: number
  gaps: number
}

export interface WegStep {
  title: string
  symbol: string | null
  file: string | null
  line: number | null
  signature: string | null
  doc: string | null
  note: string | null
  gap: string | null
  branches: { label: string; steps: WegStep[] }[]
}

export interface Weg extends Omit<WegSummary, 'steps' | 'gaps'> {
  built_at_commit: string | null
  graph_found: boolean
  steps: WegStep[]
}

export const wege = {
  list: () => request<WegSummary[]>('GET', '/wege'),
  get: (id: string) => request<Weg>('GET', `/wege/${encodeURIComponent(id)}`),
}
