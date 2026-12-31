// Standardwerte aus docs/neu/konfiguration.md. Gelten, solange der Server einen Schlüssel nicht liefert.
import type { Curve, FieldConfig, Motion, UiConfig } from '../api-typen.ts'

const SOFT: Curve = [0.25, 1, 0.5, 1]
const motion = (duration_ms: number): Motion => ({ duration_ms, curve: SOFT })

function field(id: string, name: string, color: string, weight_day: number, weight_evening: number): FieldConfig {
  return { id, name, color, color_dark: 'auto', text: 'auto', text_dark: 'auto', weight_day, weight_evening }
}

export const DEFAULT_UI: UiConfig = {
  side: 'right',
  fields: [
    field('privat', 'Privat', '#f7bccb', 0.75, 0.9),
    field('gaming', 'Gaming', '#b79fff', 0.65, 1.35),
    field('netzwerk', 'Netzwerk', '#1fa97c', 0.95, 0.85),
    field('projekte', 'Projekte', '#ff5a36', 1.1, 1.25),
    field('arbeit', 'Arbeit', '#b4c3d0', 1.55, 0.65),
  ],
  colors: {
    dot: '#0a0a0a',
    dot_dark: '#f4f1ea',
    new: '#ffffff',
    new_dark: '#f4f1ea',
    settings: '#0a0a0a',
    calm: 100,
  },
  filing: { mode: 'auto', learn: true },
  fields_auto: true,
  fields_reshape: true,
  time: { day_from: '07:00', evening_from: '20:00', dark: 'evening' },
  fonts: { heading: 'heros', body: 'atkinson', code: 'atkinson-mono', size: 18 },
  motion: {
    reduce: 'system',
    speed: 100,
    open: motion(640),
    close: motion(640),
    search_morph: motion(380),
    release: motion(420),
    drag_follow: motion(120),
    grow: { ...motion(260), amount: 16 },
    text: { duration_ms: 160, curve: [0.25, 0.1, 0.25, 1] },
    dot_pulse: { duration_ms: 1100 },
  },
}

/** Farben für neue Felder, in dieser Reihenfolge vergeben. */
export const PALETTE = [
  '#b4c3d0',
  '#ff5a36',
  '#1fa97c',
  '#b79fff',
  '#f7bccb',
  '#ffc629',
  '#62b4ff',
  '#bfd941',
  '#d9c39b',
  '#53cbc8',
  '#cf8550',
  '#ff6fb0',
]

type Tree = { [key: string]: unknown }
const isTree = (v: unknown): v is Tree => typeof v === 'object' && v !== null && !Array.isArray(v)

function merge(base: Tree, over: Tree): Tree {
  const out: Tree = { ...base }
  for (const key of Object.keys(base)) {
    const value = over[key]
    if (value === undefined || value === null) continue
    out[key] = isTree(base[key]) ? (isTree(value) ? merge(base[key], value) : base[key]) : value
  }
  return out
}

/** `values.ui` aus `GET /settings` mit den Standardwerten auffüllen; fremde Schlüssel entfallen. */
export function readUi(values: unknown): UiConfig {
  const ui = isTree(values) ? values.ui : undefined
  if (!isTree(ui)) return DEFAULT_UI
  return merge(DEFAULT_UI as unknown as Tree, ui) as unknown as UiConfig
}
