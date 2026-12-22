// Speichern aus der Leiste: Ist es eine Suche oder ein Eintrag, wohin damit, und welche Ziele zeigen die Felder?
// Reine Funktionen ohne DOM; Regeln und Verhältnisse folgen dem Prototyp.
import type { AssignItem, Field, FieldId, Id, NewEntry, Suggestion, SuggestResponse, Target, UiConfig } from '../api-typen.ts'
import { area, type Polygon } from './engine.ts'
import { fitBlock, type Block, type FlowOptions, type Word } from './fluss.ts'

/** Wohin mit …? Entweder ein Text, der noch nicht gespeichert ist, oder vorhandene Einträge. */
export interface Pick {
  title: string
  draft: string | null
  items: AssignItem[]
  /** Hier liegen die Einträge schon. */
  here: { field: FieldId; topic: Id | null }[]
  /** Feld, das zuerst offen liegt. */
  field: FieldId | null
  /** Kommt aus der Liste der nicht zugeordneten; „Zurück“ führt danach wieder dorthin. */
  loose?: boolean
}

/** Kurze Wörter suchen, Sätze sollen gespeichert werden. */
export function isNote(query: string): boolean {
  const q = query.trim()
  return q.length > 30 || /\n|[:.,;]\s|[:.]$/.test(query) || q.split(/\s+/).length > 4
}

/** „Titel: Rest“, „Titel. Rest“ oder eine erste Zeile werden Titel und Text. */
export function splitNote(value: string): NewEntry {
  const text = value.trim()
  const at = text.search(/[:.](\s|$)|\n/)
  // Unter drei Zeichen ist es eher eine Abkürzung als ein Titel.
  if (at < 3 || at > 59) return { text }
  const rest = text.slice(at + 1).trim()
  return rest ? { title: text.slice(0, at).trim(), text: rest } : { text }
}

/** Muss der Nutzer das Ziel selbst wählen? Schwellen: docs/neu/konfiguration.md, `[ui.filing]`. */
export function mustAsk(mode: UiConfig['filing']['mode'], suggestion: Suggestion | null): boolean {
  if (!suggestion) return true
  if (suggestion.reason === 'rule') return false
  if (mode === 'ask') return true
  return mode === 'unsure' && suggestion.reason === 'embedding' && suggestion.confidence < 0.9
}

/** Thema beginnt mit dem Getippten; passt keines so, genügt es, wenn das Getippte darin vorkommt. */
function topicFilter(fields: Field[], filter: string): (name: string) => boolean {
  const q = filter.trim().toLowerCase()
  if (!q) return () => true
  const starts = (name: string) => name.toLowerCase().startsWith(q) || name.toLowerCase().split(/[\s-]+/).some((w) => w.startsWith(q))
  const any = fields.some((f) => f.topics.some((t) => starts(t.name)))
  return (name) => (any ? starts(name) : name.toLowerCase().includes(q))
}

export interface TargetView {
  /** Gewicht der Fläche je Feld. */
  weights: number[]
  /** Feld, das groß liegt; -1 = keines. */
  lead: number
  /** Ziele je Feld als Wörter. */
  words: Word[][]
  /** Ziel der Eingabetaste; `null`, wenn es keines gibt. */
  aim: { target: Target; field: number; label: string; fresh: boolean } | null
}

const strongest = (list: Suggestion[], field: FieldId) =>
  Math.max(0, ...list.filter((s) => s.field === field).map((s) => s.confidence))

function wordsFor(field: Field, names: { id: Id | null; name: string }[], look: (id: Id | null) => Word['look'], hereLabel: string, freshLabel: (name: string) => string): Word[] {
  if (!names.length) return [{ t: hereLabel, look: look(null), act: { target: { field: field.id }, label: field.name } }]
  return names.map((n, i) => {
    const kind = look(n.id)
    return {
      t: n.id === null ? freshLabel(n.name) : n.name,
      look: kind,
      act: { target: n.id === null ? { field: field.id, new_topic: n.name } : { topic: n.id }, label: n.name },
      after: i < names.length - 1 && kind !== 'aim' ? ',' : '',
    }
  })
}

export interface TargetTexts {
  /** Ziel ohne Thema, in Feldern, die noch keines haben. */
  here: string
  fresh: (name: string) => string
}

/** Beim Tippen eines Eintrags: Felder so groß wie ihr Vorschlag, das vorgeschlagene Thema markiert. */
export function draftTargets(fields: Field[], suggest: SuggestResponse | null, base: number[], texts: TargetTexts): TargetView {
  const all = suggest ? [...(suggest.suggestion ? [suggest.suggestion] : []), ...suggest.alternatives] : []
  const strength = fields.map((f) => strongest(all, f.id))
  const total = strength.reduce((a, b) => a + b, 0)
  const lead = suggest?.suggestion ? fields.findIndex((f) => f.id === suggest.suggestion!.field) : -1
  const topic = suggest?.suggestion?.topic ?? null
  return {
    weights: total > 0 ? strength.map((s) => 0.1 + (0.62 * s) / total) : base,
    lead,
    words: fields.map((f, i) =>
      wordsFor(f, f.topics, (id) => (i === lead && id === (topic?.id ?? null) ? 'aim' : undefined), texts.here, texts.fresh),
    ),
    aim: lead < 0 ? null : {
      target: topic ? { topic: topic.id } : { field: fields[lead].id },
      field: lead,
      label: topic?.name ?? fields[lead].name,
      fresh: false,
    },
  }
}

/** „Wohin mit …?“: Themen antippen oder über den Namen finden; ein unbekannter Name legt ein Thema an. */
export function pickTargets(fields: Field[], pick: Pick, filter: string, chosen: number, suggest: SuggestResponse | null, compact: boolean, texts: TargetTexts): TargetView {
  const typed = filter.trim()
  const fits = topicFilter(fields, filter)
  const topics = fields.map((f) => f.topics.filter((t) => fits(t.name)))
  const found = topics.findIndex((l) => l.length > 0)
  const unknown = !!typed && found < 0
  const all = suggest ? [...(suggest.suggestion ? [suggest.suggestion] : []), ...suggest.alternatives] : []
  const lead = typed && !unknown ? found : Math.max(0, chosen)
  const weights = fields.map((f, i) => {
    if (unknown) return i === lead ? 1.5 : 1
    if (typed) return i === lead ? 1.9 : topics[i].length ? 1 : 0.16
    return (i === lead ? (compact ? 3.4 : 2) : 1) + Math.min(0.5, strongest(all, f.id) * 0.5)
  })
  const isHere = (field: Field, id: Id | null) => pick.here.some((h) => h.field === field.id && h.topic === id)
  const first = typed && !unknown ? topics[lead][0] : null
  return {
    weights,
    lead,
    words: fields.map((f, i) => {
      if (unknown) return wordsFor(f, [{ id: null, name: typed }], () => (i === lead ? 'aim' : undefined), texts.here, texts.fresh)
      if (typed && !topics[i].length) return []
      return wordsFor(f, topics[i], (id) => (first && id === first.id && i === lead ? 'aim' : isHere(f, id) ? 'here' : undefined), texts.here, texts.fresh)
    }),
    aim: unknown
      ? { target: { field: fields[lead].id, new_topic: typed }, field: lead, label: fields[lead].name, fresh: true }
      : first
        ? { target: { topic: first.id }, field: lead, label: first.name, fresh: false }
        : null,
  }
}

/** Name und Ziele eines Felds. `fan`: am Handy liegt ein Feld groß über dem Fächer, dann eine Zeile je Thema. */
export function fitTargets(polygons: Polygon[], name: string, words: Word[], lead: boolean, fan: boolean, o: Omit<FlowOptions, 'fsMin' | 'fsMax' | 'gap'> & { textScale: number }): Block | null {
  const { compact, scale, textScale } = o
  const best = (list: (Block | null)[]) => list.reduce<Block | null>((a, b) => (b && (!a || b.value > a.value) ? b : a), null)
  const wide = polygons.reduce<Polygon | null>((a, b) => (!a || area(b) > area(a) ? b : a), null)
  if (!wide) return null
  if (fan && lead && words.length) {
    const ys = wide.map((p) => p[1])
    const room = Math.min(Math.max(...ys), o.floor ?? 1e9) - Math.min(...ys)
    const lh = Math.min(48 * scale, Math.max(27 * scale, (room - 108 * scale) / words.length))
    const fs = Math.min(25 * textScale, lh * 0.6)
    const block = fitBlock(wide, name, words.map((w) => ({ words: [{ ...w, after: '' }], fs, lh })), { ...o, fsMin: 34 * scale, fsMax: 60 * scale, gap: 6 * scale, rough: true })
    if (block) return block
  }
  if (words.length) {
    const sizes = compact ? (lead ? [22, 20, 18, 16, 14.5] : [16, 14.5]) : lead ? [34, 30, 27, 24, 21, 18.5] : [25, 22, 19, 17]
    for (const size of sizes) {
      const fs = size * textScale
      const p = { words, fs, lh: fs * (compact ? 1.62 : 1.5) }
      const options = {
        ...o,
        fsMin: (compact ? 20 : 34) * scale,
        fsMax: (compact ? (lead ? 60 : 34) : lead ? 130 : 80) * scale,
        gap: (compact ? 8 : 13) * scale,
        maxWidth: (compact ? 340 : 640) * scale,
        rough: true,
      }
      const block = best(polygons.map((poly) => fitBlock(poly, name, [p], options)))
      if (block) return block
    }
    const fs = (compact ? 14.5 : 18) * textScale
    const short = { words, fs, lh: fs * 1.56, cut: 2 }
    const block = best(polygons.map((poly) => fitBlock(poly, name, [short], { ...o, fsMin: (compact ? 17 : 26) * scale, fsMax: (compact ? 34 : 70) * scale, gap: 9 * scale, rough: true })))
    if (block) return block
  }
  return fitBlock(wide, name, [], { ...o, fsMin: (compact ? 11 : 17) * scale, fsMax: (compact ? 26 : 54) * scale, gap: 0 })
}
