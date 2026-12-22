// Die zehn Bereiche: Reihenfolge, Titel und der Satz in der Übersicht. Begriffe nach docs/neu/glossar.md.
import type { UiConfig } from '../api-typen.ts'
import { HEADING_FONTS, BODY_FONTS } from '../kern/schriften.ts'
import { text, type TextKey } from '../texte/index.ts'
import type { Editor } from './daten.ts'
import type { AreaId } from './posten.tsx'

export interface Area {
  id: AreaId
  title: TextKey
  /** Kommt mit W3b; bis dahin steht dort ein Hinweis. */
  later?: boolean
}

export const AREAS: Area[] = [
  { id: 'aussehen', title: 'einstellungen.area.aussehen' },
  { id: 'felder', title: 'einstellungen.area.felder' },
  { id: 'speichern', title: 'einstellungen.area.speichern' },
  { id: 'suchen', title: 'einstellungen.area.suchen' },
  { id: 'agenten', title: 'einstellungen.area.agenten' },
  { id: 'sichern', title: 'einstellungen.area.sichern' },
  { id: 'pflege', title: 'einstellungen.area.pflege' },
  { id: 'team', title: 'einstellungen.area.team' },
  { id: 'server', title: 'einstellungen.area.server' },
  { id: 'datei', title: 'einstellungen.area.datei' },
]

export const isArea = (id: string): id is AreaId => AREAS.some((a) => a.id === id)

const list = (names: string[]) => (names.length > 2 ? `${names.slice(0, 2).join(', ')} ${text('einstellungen.more', { n: names.length - 2 })}` : names.join(', '))

/** Ein Satz je Bereich: was gerade gilt. `serverLine` kommt aus `GET /health`, solange es lädt, bleibt er leer. */
export function summary(id: AreaId, ui: UiConfig, editor: Editor, changed: string[], serverLine: string): string {
  switch (id) {
    case 'aussehen': {
      const light = text(`einstellungen.light.${ui.time.dark}.short` as TextKey)
      return text('einstellungen.sum.aussehen', { light, heading: HEADING_FONTS[ui.fonts.heading]?.name ?? '', body: BODY_FONTS[ui.fonts.body]?.name ?? '' })
    }
    case 'felder':
      return text('einstellungen.sum.felder', { count: ui.fields.length, names: list(ui.fields.map((f) => f.name)) })
    case 'speichern':
      return text('einstellungen.sum.speichern')
    case 'suchen':
      return text('einstellungen.sum.suchen', { ms: editor.autosave_ms })
    case 'sichern':
      return text('einstellungen.sum.sichern')
    case 'pflege':
      return text('einstellungen.sum.pflege')
    case 'team':
      return text('einstellungen.sum.team')
    case 'agenten':
      return text('einstellungen.sum.agenten')
    case 'server':
      return serverLine || text('kern.loading')
    case 'datei':
      return changed.length ? text('einstellungen.sum.datei', { count: changed.length }) : text('einstellungen.sum.datei_none')
    default:
      return text('einstellungen.later.short')
  }
}
