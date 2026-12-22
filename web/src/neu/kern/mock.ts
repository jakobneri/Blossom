// Erfundene Daten für die Entwicklung ohne Server. `?felder=8` zeigt 1 bis 12 Felder.
import type {
  EntryDetail,
  EntryHit,
  EntryLink,
  EntrySummary,
  Field,
  FieldConfig,
  FieldHits,
  FieldSearch,
  UiConfig,
} from '../api-typen.ts'
import type { EntryQuery, NeuApi } from './api.ts'
import { fieldTones } from './farben.ts'
import { sampleFields, type SampleField } from './mock-daten.ts'
import { DEFAULT_UI } from './standard.ts'

const NOW = 1_798_000_000_000
const DAY = 86_400_000
const uuid = (kind: number, n: number) => `019b4c${kind.toString(16).padStart(2, '0')}-0000-7000-8000-${String(n).padStart(12, '0')}`

export function mockUi(count: number): UiConfig {
  const fields = sampleFields(count).map(
    (f): FieldConfig => ({
      id: f.id,
      name: f.name,
      color: f.color,
      color_dark: 'auto',
      text: 'auto',
      text_dark: 'auto',
      weight_day: f.day / 20,
      weight_evening: f.evening / 20,
    }),
  )
  return { ...DEFAULT_UI, neu_enabled: true, fields }
}

interface Store {
  samples: SampleField[]
  entries: EntryDetail[]
  read: Set<string>
}

function build(ui: UiConfig, samples: SampleField[]): Store {
  const entries: EntryDetail[] = []
  const byTitle = new Map<string, EntryDetail>()
  let n = 0
  samples.forEach((field, fi) => {
    field.topics.forEach((topic, ti) => {
      topic.entries.forEach((s) => {
        n++
        const detail: EntryDetail = {
          kind: s.author === 'agent' ? 'knowledge' : 'note',
          id: uuid(1, n),
          title: s.title,
          preview: s.text.split('\n')[0],
          author: { kind: s.author ?? 'user', name: s.author === 'agent' ? 'Claude' : null },
          placement: { field: field.id, topic: { id: uuid(2, fi * 10 + ti + 1), name: topic.name }, origin: 'user', confidence: null },
          suggestion: null,
          is_new: !!s.fresh,
          expired: !!s.expired,
          updated_at: NOW - (s.days ?? 10) * DAY,
          version: 1,
          text: s.text,
          tags: [],
          path: null,
          created_at: NOW - ((s.days ?? 10) + 3) * DAY,
          deleted_at: null,
          locked: false,
          links: [],
          replaces: null,
          replaced_by: null,
        }
        entries.push(detail)
        byTitle.set(s.title.toLowerCase(), detail)
      })
    })
  })
  // [[Verbindungen]] im Text und Einträge im selben Thema als Verbindungen.
  for (const entry of entries) {
    const links: EntryLink[] = []
    for (const m of entry.text.matchAll(/\[\[([^\]]+)\]\]/g)) {
      const target = byTitle.get(m[1].toLowerCase())
      if (target) links.push({ kind: target.kind, id: target.id, title: target.title, field: target.placement?.field ?? null, relation: 'links_to' })
    }
    for (const other of entries) {
      if (other !== entry && other.placement?.topic?.id === entry.placement?.topic?.id && links.length < 3 && !links.some((l) => l.id === other.id))
        links.push({ kind: other.kind, id: other.id, title: other.title, field: other.placement?.field ?? null, relation: 'same_topic' })
    }
    entry.links = links
  }
  void ui
  return { samples, entries, read: new Set() }
}

const summary = (e: EntryDetail, store: Store): EntrySummary => {
  const { text, tags, path, created_at, deleted_at, links, replaces, replaced_by, ...rest } = e
  void text, tags, path, created_at, deleted_at, links, replaces, replaced_by
  return { ...rest, is_new: e.is_new && !store.read.has(e.id) }
}

export function mockFields(ui: UiConfig, store: Store): Field[] {
  return ui.fields.map((config) => {
    const sample = store.samples.find((s) => s.id === config.id)!
    const inField = store.entries.filter((e) => e.placement?.field === config.id)
    return {
      id: config.id,
      name: config.name,
      weight_day: config.weight_day,
      weight_evening: config.weight_evening,
      usage: 1,
      entries: inField.length,
      new_entries: inField.filter((e) => e.is_new && !store.read.has(e.id)).length,
      newest: inField
        .filter((e) => e.is_new && !store.read.has(e.id))
        .sort((a, b) => b.updated_at - a.updated_at)
        .slice(0, 2)
        .map((e) => ({ kind: e.kind, id: e.id, title: e.title })),
      tones: fieldTones(config, ui.colors.calm),
      topics: sample.topics.map((t) => {
        const list = inField.filter((e) => e.placement?.topic?.name === t.name)
        return {
          id: list[0]?.placement?.topic?.id ?? uuid(2, 0),
          name: t.name,
          field: config.id,
          entries: list.length,
          new_entries: list.filter((e) => e.is_new && !store.read.has(e.id)).length,
          updated_at: NOW,
          version: 1,
        }
      }),
    }
  })
}

const words = (q: string) => q.toLowerCase().split(/\s+/).filter(Boolean)
const mark = (text: string, ws: string[]) =>
  ws.reduce((t, w) => t.replace(new RegExp(`(${w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')})`, 'gi'), '**$1**'), text)

function search(store: Store, ui: UiConfig, q: string): FieldSearch {
  const ws = words(q)
  if (!ws.length) return { query: q, groups: [], best: null }
  const scored = store.entries
    .map((e) => {
      const hay = `${e.title} ${e.text}`.toLowerCase()
      const hits = ws.filter((w) => hay.includes(w))
      const score = hits.length ? hits.length / ws.length + (e.title.toLowerCase().includes(ws[0]) ? 0.5 : 0) : 0
      return { e, score }
    })
    .filter((x) => x.score > 0 && x.score >= 0.99 * 0 + (ws.length > 1 ? 0.5 : 0))
    .sort((a, b) => b.score - a.score)
  const by = new Map<string | null, typeof scored>()
  for (const s of scored) by.set(s.e.placement?.field ?? null, [...(by.get(s.e.placement?.field ?? null) ?? []), s])
  const total = scored.reduce((sum, s) => sum + s.score, 0) || 1
  const groups: FieldHits[] = ui.fields
    .filter((f) => by.has(f.id))
    .map((f) => {
      const list = by.get(f.id)!
      return {
        field: f.id,
        share: list.reduce((sum, s) => sum + s.score, 0) / total,
        total: list.length,
        more: false,
        hits: list.slice(0, 3).map((s): EntryHit => {
          const at = s.e.text.toLowerCase().indexOf(ws[0])
          const from = Math.max(0, at - 40)
          const snippet = at < 0 ? s.e.preview : `${from ? '… ' : ''}${s.e.text.slice(from, from + 130)}`
          return { ...summary(s.e, store), snippet: mark(snippet, ws), score: s.score }
        }),
      }
    })
    .sort((a, b) => b.share - a.share)
  const best = scored[0]?.e ?? null
  return { query: q, groups, best }
}

export function mockApi(): NeuApi {
  const wanted = Number(new URLSearchParams(location.search).get('felder') ?? 5)
  const count = Math.min(12, Math.max(1, Math.round(wanted) || 5))
  const ui = mockUi(count)
  const store = build(ui, sampleFields(count))
  const wait = <T>(value: T) => new Promise<T>((resolve) => setTimeout(() => resolve(value), 40))
  return {
    session: async () => {},
    ui: async () => ui,
    fields: async () => ({
      fields: mockFields(ui, store),
      unassigned: { entries: 3, new_entries: 1 },
      settings_version: 1,
    }),
    entries: async (q: EntryQuery) => {
      let list = store.entries.filter((e) => !e.deleted_at)
      if (q.field) list = list.filter((e) => e.placement?.field === q.field)
      if (q.topic) list = list.filter((e) => e.placement?.topic?.id === q.topic)
      if (q.new) list = list.filter((e) => e.is_new && !store.read.has(e.id))
      list = [...list].sort((a, b) => b.updated_at - a.updated_at)
      const items = list.slice(0, q.limit ?? 100).map((e) => summary(e, store))
      return wait({ items, total: list.length, next_cursor: null })
    },
    entry: async (kind, id) => {
      const found = store.entries.find((e) => e.kind === kind && e.id === id)
      if (!found) throw new Error('not found')
      return wait({ ...found, is_new: found.is_new && !store.read.has(found.id) })
    },
    markRead: async (items) => {
      for (const i of items) store.read.add(i.id)
    },
    search: async (q) => wait(search(store, ui, q)),
  }
}
