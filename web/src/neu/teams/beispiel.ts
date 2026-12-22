// Erfundene Teams für Mock-Betrieb und Tests.
import type { Field, FieldsResponse } from '../api-typen.ts'
import type { TeamQuelle, Workspace } from './typen.ts'

const tones = { day: '#62b4ff', day_large: '#a1cffb', evening: '#055893', evening_large: '#092d4b', text_day: '#000000', text_evening: '#ffffff' }
const feld = (id: string, name: string, entries: number, neu: number): Field => ({
  id, name, weight_day: 1, weight_evening: 1, usage: 1, entries, new_entries: neu, newest: Array.from({ length: Math.min(neu, 2) }, (_, k) => ({ kind: 'note' as const, id: `${id}-neu-${k}`, title: `Neuer Eintrag ${k + 1}` })), tones, topics: [],
})

export const beispielWorkspaces: Workspace[] = [
  { id: 'u1', kind: 'personal', name: 'Persönlich', slug: 'u1', role: 'owner' },
  { id: 't1', kind: 'team', name: 'Werkstatt Nord', slug: 'werkstatt-nord', role: 'member' },
  { id: 't2', kind: 'team', name: 'Chor', slug: 'chor', role: 'guest' },
]

const personal: FieldsResponse = {
  fields: ['Reisen', 'Garten', 'Server', 'Küche', 'Musik', 'Lesen', 'Sport', 'Fotos'].map((n, i) => feld(n.toLowerCase(), n, 4 + i, i % 3 === 0 ? 1 : 0)),
  unassigned: { entries: 2, new_entries: 0 },
  settings_version: 1,
}
const startfelder = (namen: string[], neu: number): FieldsResponse => ({
  fields: namen.map((n, i) => feld(n.toLowerCase(), n, 3 + i, i === 0 ? neu : 0)),
  unassigned: { entries: 0, new_entries: 0 },
  settings_version: 1,
})

export const teamQuelleMock: TeamQuelle = {
  workspaces: async () => beispielWorkspaces,
  fields: async (ws) =>
    ws === 't1' ? startfelder(['Aufträge', 'Material', 'Kunden'], 2) : ws === 't2' ? startfelder(['Stimmen', 'Termine', 'Lieder', 'Orte', 'Kasse'], 0) : personal,
}
