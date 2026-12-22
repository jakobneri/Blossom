import type { FieldsResponse } from '../api-typen.ts'
import type { TeamZeile, Workspace } from './typen.ts'

/** Die fünf Felder, die ein Team bis zu eigenen Feldern zeigt (docs/neu/vertrag.md, Abschnitt Später). */
export const STARTFELDER = 5

export function zeileVon(ws: Workspace | null, f: FieldsResponse): TeamZeile {
  const eintraege = f.fields.reduce((n, x) => n + x.entries, 0) + f.unassigned.entries
  const neu = f.fields.reduce((n, x) => n + x.new_entries, 0) + f.unassigned.new_entries
  return {
    id: ws && ws.kind === 'team' ? ws.id : null,
    name: ws && ws.kind === 'team' ? ws.name : null,
    role: ws?.role ?? 'owner',
    nurLesen: ws?.role === 'guest',
    felder: f.fields.length,
    eintraege,
    neu,
    startfelder: !!ws && ws.kind === 'team' && f.fields.length === STARTFELDER,
  }
}

/** Persönlich zuerst, dann die Teams nach Name. Gibt es mehrere persönliche Einträge, zählt der erste. */
export function sortiert(workspaces: Workspace[]): { persoenlich: Workspace | null; teams: Workspace[] } {
  const persoenlich = workspaces.find((w) => w.kind === 'personal') ?? null
  const teams = workspaces.filter((w) => w.kind === 'team').sort((a, b) => a.name.localeCompare(b.name, 'de'))
  return { persoenlich, teams }
}

/** Findet die aktive Zeile; ein unbekanntes Team fällt auf Persönlich zurück (Mitgliedschaft entzogen). */
export function aktiveId(workspaces: Workspace[], gewollt: string | null): string | null {
  return workspaces.some((w) => w.kind === 'team' && (w.id === gewollt || w.slug === gewollt)) ? gewollt : null
}
