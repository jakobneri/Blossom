// Erfundene Daten für die Entwicklung ohne Server. `?felder=8` zeigt 1 bis 12 Felder.
import type { Field, FieldConfig, UiConfig } from '../api-typen.ts'
import type { NeuApi } from './api.ts'
import { fieldTones } from './farben.ts'
import { DEFAULT_UI, PALETTE } from './standard.ts'

const SAMPLES: [name: string, topics: string[], fresh: number][] = [
  ['Reisen', ['Italien', 'Bahnfahren', 'Packliste'], 1],
  ['Garten', ['Beete', 'Kompost'], 0],
  ['Server', ['Sicherung', 'Aktualisierung', 'Netz'], 2],
  ['Küche', ['Brot', 'Vorräte'], 0],
  ['Musik', ['Gitarre', 'Noten'], 0],
  ['Lesen', ['Romane', 'Ausleihe'], 1],
  ['Sport', ['Laufen', 'Klettern'], 0],
  ['Fotos', ['Objektive', 'Abzüge'], 0],
  ['Werkstatt', ['Holz', 'Fahrrad'], 3],
  ['Sprachen', ['Italienisch'], 0],
  ['Wetter', ['Messwerte'], 0],
  ['Spiele', ['Brettspiele'], 0],
]

const id = (n: number) => `019b4c00-0000-7000-8000-${String(n).padStart(12, '0')}`

export function mockUi(count: number): UiConfig {
  const fields = SAMPLES.slice(0, count).map(
    ([name], i): FieldConfig => ({
      id: name.toLowerCase().replace('ü', 'ue'),
      name,
      color: PALETTE[(i + 5) % PALETTE.length],
      color_dark: 'auto',
      text: 'auto',
      text_dark: 'auto',
      weight_day: [1.4, 1, 0.8, 1.1][i % 4],
      weight_evening: [0.7, 1.2, 1, 1.3][i % 4],
    }),
  )
  return { ...DEFAULT_UI, neu_enabled: true, fields }
}

export function mockFields(ui: UiConfig): Field[] {
  return ui.fields.map((config, i) => {
    const [, topics, fresh] = SAMPLES[i]
    return {
      id: config.id,
      name: config.name,
      weight_day: config.weight_day,
      weight_evening: config.weight_evening,
      usage: 1,
      entries: topics.length * 3,
      new_entries: fresh,
      newest: [],
      tones: fieldTones(config, ui.colors.calm),
      topics: topics.map((name, k) => ({
        id: id(i * 10 + k + 1),
        name,
        field: config.id,
        entries: 3,
        new_entries: k === 0 ? fresh : 0,
        updated_at: 1_798_000_000_000,
        version: 1,
      })),
    }
  })
}

export function mockApi(): NeuApi {
  const wanted = Number(new URLSearchParams(location.search).get('felder') ?? 5)
  const ui = mockUi(Math.min(12, Math.max(1, Math.round(wanted) || 5)))
  return {
    session: async () => {},
    ui: async () => ui,
    fields: async () => ({
      fields: mockFields(ui),
      unassigned: { entries: 3, new_entries: 1 },
      settings_version: 1,
    }),
  }
}
