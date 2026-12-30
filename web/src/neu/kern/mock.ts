// Erfundene Daten für die Entwicklung ohne Server. `?felder=8` zeigt 1 bis 12 Felder.
import type {
  AssignRequest,
  AssignResponse,
  EntryDetail,
  EntryHit,
  EntryLink,
  EntrySummary,
  Field,
  FieldConfig,
  FieldHits,
  FieldSearch,
  NewEntry,
  NewRule,
  Placement,
  SavedEntry,
  SavedRule,
  SuggestRequest,
  SuggestResponse,
  Suggestion,
  Target,
  TopicRef,
  Topic,
  UiConfig,
} from '../api-typen.ts'
import { beispielAnsicht } from '../code/beispiel.ts'
import { stellenSuchen } from '../code/modell.ts'
import { ApiError, type EntryQuery, type Fassung, type NeuApi } from './api.ts'
import { fieldTones } from './farben.ts'
import { UNASSIGNED, sampleFields, type SampleEntry, type SampleField } from './mock-daten.ts'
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
  return { ...DEFAULT_UI, fields }
}

interface MockTopic extends TopicRef {
  field: string
  version: number
}

interface Store {
  topics: MockTopic[]
  entries: EntryDetail[]
  read: Set<string>
  rules: NewRule[]
  /** Frühere Fassungen je Eintrag. */
  history: Map<string, Fassung[]>
  /** Zähler für neue IDs und Zeiten. */
  tick: number
}

function build(samples: SampleField[]): Store {
  const entries: EntryDetail[] = []
  const topics: MockTopic[] = []
  const byTitle = new Map<string, EntryDetail>()
  const add = (s: SampleEntry, placement: Placement | null) => {
    const detail = newEntry(uuid(1, entries.length + 1), s, placement)
    entries.push(detail)
    byTitle.set(s.title.toLowerCase(), detail)
  }
  samples.forEach((field, fi) =>
    field.topics.forEach((topic, ti) => {
      const ref = { id: uuid(2, fi * 10 + ti + 1), name: topic.name }
      topics.push({ ...ref, field: field.id, version: 1 })
      topic.entries.forEach((s) => add(s, { field: field.id, topic: ref, origin: 'user', confidence: null }))
    }),
  )
  UNASSIGNED.forEach((s) => add(s, null))
  // [[Verbindungen]] im Text und Einträge im selben Thema als Verbindungen.
  for (const entry of entries) {
    const links: EntryLink[] = []
    for (const m of entry.text.matchAll(/\[\[([^\]]+)\]\]/g)) {
      const target = byTitle.get(m[1].toLowerCase())
      if (target) links.push({ kind: target.kind, id: target.id, title: target.title, field: target.placement?.field ?? null, relation: 'links_to' })
    }
    for (const other of entries) {
      if (entry.placement && other !== entry && other.placement?.topic?.id === entry.placement.topic?.id && links.length < 3 && !links.some((l) => l.id === other.id))
        links.push({ kind: other.kind, id: other.id, title: other.title, field: other.placement?.field ?? null, relation: 'same_topic' })
    }
    entry.links = links
  }
  // Ersetzte Einträge nennen den neueren und umgekehrt.
  for (const s of samples.flatMap((f) => f.topics.flatMap((t) => t.entries))) {
    const old = byTitle.get(s.title.toLowerCase())
    const next = s.replaced_by && byTitle.get(s.replaced_by.toLowerCase())
    if (!old || !next) continue
    old.expired = true
    old.replaced_by = { kind: next.kind, id: next.id, title: next.title }
    next.replaces = { kind: old.kind, id: old.id, title: old.title }
  }
  return { topics, entries, read: new Set(), rules: [], history: new Map(), tick: 0 }
}

function newEntry(id: string, s: SampleEntry, placement: Placement | null): EntryDetail {
  const days = s.days ?? 10
  return {
    kind: s.author === 'agent' ? 'knowledge' : 'note',
    id,
    title: s.title,
    preview: s.text.split('\n')[0],
    author: { kind: s.author ?? 'user', name: s.author === 'agent' ? 'Claude' : null },
    placement,
    suggestion: null,
    is_new: !!s.fresh,
    expired: !!s.expired,
    updated_at: NOW - days * DAY,
    version: 1,
    text: s.text,
    tags: [],
    path: null,
    created_at: NOW - (days + 3) * DAY,
    deleted_at: null,
    locked: false,
    links: [],
    replaces: null,
    replaced_by: null,
  }
}

const significant = (value: string) => value.toLowerCase().split(/[^a-zäöüß0-9]+/).filter((w) => w.length > 4)

/** Nachbildung des Einsortierens: feste Regel, Themenname im Text, dann gemeinsame Wörter statt Embeddings. */
function suggest(store: Store, { text, title }: SuggestRequest, except?: string): SuggestResponse {
  const hay = `${title ?? ''} ${text}`.toLowerCase()
  const list: Suggestion[] = []
  for (const topic of store.topics) {
    const ref = { id: topic.id, name: topic.name }
    const rule = store.rules.some((r) => 'topic' in r.target && r.target.topic === topic.id && r.words.some((w) => hay.includes(w.toLowerCase())))
    const named = hay.includes(topic.name.toLowerCase())
    const words = new Set(significant(hay))
    const shared = store.entries
      .filter((e) => e.id !== except && e.placement?.topic?.id === topic.id)
      .reduce((sum, e) => sum + [...words].filter((w) => `${e.title} ${e.text}`.toLowerCase().includes(w)).length, 0)
    const confidence = rule || named ? 1 : 1 - 0.72 ** shared
    if (confidence > 0) list.push({ field: topic.field, topic: ref, confidence, reason: rule ? 'rule' : named ? 'topic' : 'embedding' })
  }
  const rank = { rule: 2, topic: 1, embedding: 0 }
  list.sort((a, b) => rank[b.reason] - rank[a.reason] || b.confidence - a.confidence)
  const sure = list[0] && list[0].confidence >= 0.25
  return { suggestion: sure ? list[0] : null, alternatives: list.slice(sure ? 1 : 0, sure ? 4 : 3) }
}

function place(store: Store, target: Target | null, origin: Placement['origin']): Placement | null {
  if (!target) return null
  if ('topic' in target) {
    const topic = store.topics.find((t) => t.id === target.topic)
    if (!topic) throw new ApiError(404, { error: 'not_found' })
    return { field: topic.field, topic: { id: topic.id, name: topic.name }, origin, confidence: null }
  }
  if (!('new_topic' in target)) return { field: target.field, topic: null, origin, confidence: null }
  let topic = store.topics.find((t) => t.field === target.field && t.name.toLowerCase() === target.new_topic.toLowerCase())
  if (!topic) store.topics.unshift((topic = { id: uuid(3, ++store.tick), name: target.new_topic, field: target.field, version: 1 }))
  return { field: topic.field, topic: { id: topic.id, name: topic.name }, origin, confidence: null }
}

function save(store: Store, body: NewEntry): SavedEntry {
  const hint = suggest(store, body)
  const auto = hint.suggestion
  const placement = body.target
    ? place(store, body.target, 'user')
    : auto && { field: auto.field, topic: auto.topic, origin: 'suggested' as const, confidence: auto.confidence }
  const title = body.title ?? body.text.split('\n')[0]
  const entry = newEntry(uuid(4, ++store.tick), { title, text: body.text, author: 'user', days: 0 }, placement)
  entry.created_at = entry.updated_at = NOW + store.tick * 1000
  store.entries.push(entry)
  const others = [...(auto ? [auto] : []), ...hint.alternatives].filter((s) => s.topic?.id !== placement?.topic?.id)
  return { entry, alternatives: others.slice(0, 3) }
}

function assign(store: Store, body: AssignRequest): AssignResponse {
  const found = body.items.map((item) => {
    const entry = store.entries.find((e) => e.id === item.id)
    if (!entry) throw new ApiError(404, { error: 'not_found' })
    if (item.version !== undefined && item.version !== entry.version) throw new ApiError(409, { error: 'conflict' })
    const target = item.target === undefined ? body.target : item.target
    if (target === undefined) throw new ApiError(422, {})
    return { entry, target, before: entry.placement }
  })
  for (const { entry, target } of found) {
    entry.placement = place(store, target, 'user')
    entry.version++
  }
  const back = (p: Placement | null): Target | null => p && (p.topic ? { topic: p.topic.id } : { field: p.field })
  const topic = found[0]?.entry.placement?.topic
  const word = found.length === 1 ? significant(found[0].entry.title).sort((a, b) => b.length - a.length)[0] : undefined
  const spelled = word && found[0].entry.title.split(/[^\p{L}\d]+/u).find((w) => w.toLowerCase() === word)
  return {
    items: found.map(({ entry }) => summary(entry, store)),
    undo: { items: found.map(({ entry, before }) => ({ kind: entry.kind, id: entry.id, version: entry.version, target: back(before) })) },
    rule_offer: topic && spelled ? { words: [spelled], target: { topic: topic.id } } : null,
  }
}

function addRule(store: Store, rule: NewRule): SavedRule {
  store.rules.push(rule)
  const target = place(store, rule.target, 'rule')!
  return { rule: { id: uuid(5, ++store.tick), words: rule.words, field: target.field, topic: target.topic, created_at: NOW, version: 1 }, assigned: 0 }
}

const summary = (e: EntryDetail, store: Store): EntrySummary => {
  const { text, tags, path, created_at, deleted_at, links, replaces, replaced_by, ...rest } = e
  void text, tags, path, created_at, deleted_at, links, replaces, replaced_by
  return { ...rest, is_new: e.is_new && !store.read.has(e.id), suggestion: e.placement ? null : suggest(store, e, e.id).suggestion }
}

export function mockFields(ui: UiConfig, store: Store): Field[] {
  return ui.fields.map((config) => {
    const inField = store.entries.filter((e) => !e.deleted_at && e.placement?.field === config.id)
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
      topics: store.topics.filter((t) => t.field === config.id).map((t) => {
        const list = inField.filter((e) => e.placement?.topic?.id === t.id)
        return {
          id: t.id,
          name: t.name,
          field: config.id,
          entries: list.length,
          new_entries: list.filter((e) => e.is_new && !store.read.has(e.id)).length,
          updated_at: NOW,
          version: t.version,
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
  const scored = store.entries.filter((e) => !e.deleted_at)
    .map((e) => {
      const hay = `${e.title} ${e.text}`.toLowerCase()
      const hits = ws.filter((w) => hay.includes(w))
      const score = hits.length ? hits.length / ws.length + (e.title.toLowerCase().includes(ws[0]) ? 0.5 : 0) : 0
      return { e, score }
    })
    .filter((x) => x.score > 0 && (ws.length === 1 || x.score >= 0.5))
    .sort((a, b) => b.score - a.score)
  const by = new Map<string | null, typeof scored>()
  for (const s of scored) by.set(s.e.placement?.field ?? null, [...(by.get(s.e.placement?.field ?? null) ?? []), s])
  const placed = scored.filter((s) => s.e.placement)
  const total = placed.reduce((sum, s) => sum + s.score, 0) || 1
  const group = (field: string | null): FieldHits => {
    const list = by.get(field)!
    return {
      field,
      share: field ? list.reduce((sum, s) => sum + s.score, 0) / total : 0,
      total: list.length,
      more: list.length > 3,
      hits: list.slice(0, 3).map((s): EntryHit => {
        const at = s.e.text.toLowerCase().indexOf(ws[0])
        // Auszug ab dem Satz oder Schritt, in dem das Wort steht.
        const from = at < 0 ? 0 : Math.max(s.e.text.lastIndexOf('. ', at) + 1, s.e.text.lastIndexOf('\n', at) + 1)
        const end = /[.!?](\s|$)/.exec(s.e.text.slice(Math.max(at, from) + 1))
        const snippet = s.e.text.slice(from, end ? Math.max(at, from) + 2 + end.index : undefined).trim()
        return { ...summary(s.e, store), snippet: mark(snippet, ws), score: s.score }
      }),
    }
  }
  const groups = ui.fields
    .filter((f) => by.has(f.id))
    .map((f) => group(f.id))
    .sort((a, b) => b.share - a.share)
  if (by.has(null)) groups.push(group(null))
  const best = scored[0]?.e ?? null
  return { query: q, groups, best }
}

function findTopic(store: Store, id: string): MockTopic {
  const found = store.topics.find((t) => t.id === id)
  if (!found) throw new ApiError(404, { error: 'not_found' })
  return found
}

function topicOf(store: Store, t: MockTopic): Topic {
  const list = store.entries.filter((e) => e.placement?.topic?.id === t.id)
  return { id: t.id, name: t.name, field: t.field, entries: list.length, new_entries: list.filter((e) => e.is_new && !store.read.has(e.id)).length, updated_at: NOW, version: t.version }
}

function find(store: Store, kind: string, id: string): EntryDetail {
  const found = store.entries.find((e) => e.kind === kind && e.id === id)
  if (!found) throw new ApiError(404, { error: 'not_found' })
  return found
}

export function mockApi(): NeuApi {
  const wanted = Number(new URLSearchParams(location.search).get('felder') ?? 5)
  const count = Number.isNaN(wanted) ? 5 : Math.min(12, Math.max(0, Math.round(wanted)))
  const ui = mockUi(count)
  const store = build(sampleFields(count))
  const wait = <T>(value: T) => new Promise<T>((resolve) => setTimeout(() => resolve(value), 40))
  return {
    session: async () => {},
    ui: async () => ui,
    fields: async () => ({
      fields: mockFields(ui, store),
      unassigned: {
        entries: store.entries.filter((e) => !e.deleted_at && !e.placement).length,
        new_entries: store.entries.filter((e) => !e.deleted_at && !e.placement && e.is_new && !store.read.has(e.id)).length,
      },
      settings_version: 1,
    }),
    entries: async (q: EntryQuery) => {
      let list = store.entries.filter((e) => !!e.deleted_at === !!q.deleted)
      if (q.unassigned) list = list.filter((e) => !e.placement)
      if (q.field) list = list.filter((e) => e.placement?.field === q.field)
      if (q.topic) list = list.filter((e) => e.placement?.topic?.id === q.topic)
      if (q.new) list = list.filter((e) => e.is_new && !store.read.has(e.id))
      list = [...list].sort((a, b) => b.updated_at - a.updated_at)
      const items = list.slice(0, q.limit ?? 100).map((e) => summary(e, store))
      return wait({ items, total: list.length, next_cursor: null })
    },
    entry: async (kind, id) => {
      const found = store.entries.find((e) => e.kind === kind && e.id === id)
      if (!found) throw new ApiError(404, { error: 'not_found' })
      return wait({ ...found, is_new: found.is_new && !store.read.has(found.id), suggestion: found.placement ? null : suggest(store, found, found.id).suggestion })
    },
    markRead: async (items) => {
      for (const i of items) store.read.add(i.id)
    },
    search: async (q) => wait(search(store, ui, q)),
    suggest: async (body) => wait(suggest(store, body)),
    save: async (body) => wait(save(store, body)),
    assign: async (body) => wait(assign(store, body)),
    addRule: async (rule) => wait(addRule(store, rule)),
    update: async (kind, id, patch) => {
      const e = find(store, kind, id)
      if (patch.version !== e.version) throw new ApiError(409, { error: 'conflict' })
      const list = store.history.get(e.id) ?? []
      list.unshift({ version: e.version, ts: e.updated_at, title: e.title, text: e.text })
      store.history.set(e.id, list)
      if (patch.title !== undefined) e.title = patch.title
      if (patch.text !== undefined) {
        e.text = patch.text
        e.preview = patch.text.split('\n')[0]
      }
      e.version += 1
      e.updated_at = NOW + ++store.tick * 1000
      await wait(null)
    },
    versions: async (kind, id) => wait(store.history.get(find(store, kind, id).id) ?? []),
    restoreVersion: async (kind, id, fassung, version) => {
      const e = find(store, kind, id)
      if (version !== e.version) throw new ApiError(409, { error: 'conflict' })
      const old = (store.history.get(e.id) ?? []).find((f) => f.version === fassung)
      if (!old) throw new ApiError(404, { error: 'not_found' })
      store.history.get(e.id)!.unshift({ version: e.version, ts: e.updated_at, title: e.title, text: e.text })
      e.title = old.title
      e.text = old.text
      e.deleted_at = null
      e.version += 1
      e.updated_at = NOW + ++store.tick * 1000
      await wait(null)
    },
    remove: async (kind, id, version) => {
      const e = find(store, kind, id)
      if (version !== e.version) throw new ApiError(409, { error: 'conflict' })
      const list = store.history.get(e.id) ?? []
      list.unshift({ version: e.version, ts: e.updated_at, title: e.title, text: e.text })
      store.history.set(e.id, list)
      e.deleted_at = NOW + ++store.tick * 1000
      e.version += 1
      await wait(null)
    },
    purge: async (kind, id, version) => {
      const e = find(store, kind, id)
      if (!e.deleted_at) throw new ApiError(409, { error: 'conflict' })
      if (version !== e.version) throw new ApiError(409, { error: 'conflict' })
      store.entries.splice(store.entries.indexOf(e), 1)
      store.history.delete(e.id)
      await wait(null)
    },
    createTopic: async (body) => {
      if (store.topics.some((t) => t.field === body.field && t.name.toLowerCase() === body.name.trim().toLowerCase())) throw new ApiError(409, { error: 'topic_exists' })
      const topic: MockTopic = { id: uuid(2, 500 + ++store.tick), name: body.name.trim(), field: body.field, version: 1 }
      store.topics.push(topic)
      return wait(topicOf(store, topic))
    },
    updateTopic: async (id, patch) => {
      const topic = findTopic(store, id)
      if (patch.version !== undefined && patch.version !== topic.version) throw new ApiError(409, { error: 'conflict' })
      const name = patch.name?.trim() ?? topic.name
      const field = patch.field ?? topic.field
      if (store.topics.some((t) => t !== topic && t.field === field && t.name.toLowerCase() === name.toLowerCase())) throw new ApiError(409, { error: 'topic_exists' })
      topic.name = name
      topic.field = field
      topic.version++
      for (const e of store.entries) if (e.placement?.topic?.id === id) e.placement = { ...e.placement, field, topic: { id, name } }
      return wait(topicOf(store, topic))
    },
    mergeTopic: async (id, body) => {
      const from = findTopic(store, id)
      const into = findTopic(store, body.into)
      if (from === into) throw new ApiError(422, {})
      for (const e of store.entries) if (e.placement?.topic?.id === id) e.placement = { ...e.placement, field: into.field, topic: { id: into.id, name: into.name } }
      store.topics.splice(store.topics.indexOf(from), 1)
      into.version++
      return wait(topicOf(store, into))
    },
    lock: async (kind, id) => {
      const e = find(store, kind, id)
      if (!e.locked) {
        e.locked = true
        e.version += 1
      }
      await wait(null)
    },
    unlock: async (kind, id) => {
      const e = find(store, kind, id)
      if (e.locked) {
        e.locked = false
        e.version += 1
      }
      await wait(null)
    },
    symbols: async (q) => wait(stellenSuchen(beispielAnsicht, q).map((s) => ({ ...s, graph: beispielAnsicht.graphId }))),
    code: async () => wait(beispielAnsicht),
  }
}
