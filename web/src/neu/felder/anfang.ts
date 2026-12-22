// Startseite: Der Name füllt sein Feld, darunter stehen Neues auf Weiß und die Themen.
// Wird es eng, fällt zuerst Text weg, nie der Name.
import type { EntryRef } from '../api-typen.ts'
import type { Polygon } from './engine.ts'
import { fitBlock, flowMargins, type Block, type FlowOptions, type Paragraph, type Word } from './fluss.ts'

export interface FieldText {
  name: string
  /** Neue Einträge; 0 = keine Zeile dafür. */
  fresh: number
  freshText: (count: number) => string
  /** Titel der neuesten neuen Einträge (`Field.newest`), neuester zuerst. */
  newest: { title: string; ref: EntryRef }[]
  topics: { id: string; name: string }[]
}

interface Variant {
  /** Faktor auf den Wert der Lage: So viel ist der Text gegenüber der Größe des Namens wert. */
  weight: number
  /** Größe der neuen Titel; 0 = Neues weglassen. */
  fresh: number
  /** Zeilen je Titel. */
  titleLines: number
  topicLines: number
  /** Nur „2 neu“ statt der Titel. */
  count?: boolean
}

const VARIANTS: Record<'wide' | 'compact', Variant[]> = {
  wide: [
    { weight: 1, fresh: 23, titleLines: 1, topicLines: Infinity },
    { weight: 0.6, fresh: 23, titleLines: 1, topicLines: 2 },
    { weight: 0.56, fresh: 21, titleLines: 2, topicLines: 2 },
    { weight: 0.5, fresh: 23, titleLines: 1, topicLines: 1, count: true },
    { weight: 0.34, fresh: 20, titleLines: 1, topicLines: 0, count: true },
    { weight: 0.25, fresh: 0, titleLines: 0, topicLines: 0 },
  ],
  compact: [
    { weight: 1, fresh: 16, titleLines: 1, topicLines: 2 },
    { weight: 0.7, fresh: 14.5, titleLines: 1, topicLines: 2 },
    { weight: 0.88, fresh: 16, titleLines: 2, topicLines: 2 },
    { weight: 0.62, fresh: 16, titleLines: 1, topicLines: 1, count: true },
    { weight: 0.42, fresh: 14.5, titleLines: 1, topicLines: 0, count: true },
    { weight: 0.3, fresh: 0, titleLines: 0, topicLines: 0 },
  ],
}

type StartOptions = Pick<FlowOptions, 'size' | 'measure' | 'compact' | 'scale' | 'obstacles' | 'floor'> & { textScale: number; rough?: boolean; fsMin?: number; fsMax?: number; gap?: number }

const plain = (value: string): Word[] => value.split(/\s+/).filter(Boolean).map((t) => ({ t }))

function paragraphs(field: FieldText, v: Variant, { compact, scale, textScale }: StartOptions): Paragraph[] {
  const out: Paragraph[] = []
  const fs = v.fresh * textScale
  const label = { fs, lh: Math.round(fs * 1.6), bold: true, fresh: true, most: v.titleLines }
  if (v.fresh && field.fresh > 0) {
    if (v.count || !field.newest.length) out.push({ ...label, words: [{ t: field.freshText(field.fresh) }], act: field.newest[0] && { open: field.newest[0].ref } })
    else
      field.newest.slice(0, compact ? 1 : 2).forEach((n, i) => {
        out.push({ ...label, words: plain(n.title), act: { open: n.ref }, before: i ? 5 * scale : 0 })
      })
  }
  if (v.topicLines && field.topics.length)
    out.push({
      words: field.topics.map((t, i) => ({ t: t.name, act: { topic: t.id }, after: i < field.topics.length - 1 ? ',' : '' })),
      fs: (compact ? 15 : 20) * textScale,
      lh: (compact ? 20.5 : 28) * textScale,
      before: out.length ? (compact ? 6 : 9) * scale : 0,
      ...(v.topicLines < Infinity ? { cut: v.topicLines, quiet: true } : {}),
    })
  return out
}

/** Name und Text eines Felds. `rough` sucht gröber und nimmt die erste passende Fassung (beim Ziehen). */
export function fitStart(polygon: Polygon, field: FieldText, o: StartOptions): Block | null {
  const { compact, scale } = o
  let best: Block | null = null
  for (const v of VARIANTS[compact ? 'compact' : 'wide']) {
    if (o.rough && v.weight === 1) continue
    // Ohne Neues bringt eine Fassung mit weniger Neuem nichts.
    if (!v.topicLines && v.fresh && !field.fresh) continue
    // Neues nicht verschweigen.
    const weight = !v.topicLines && !v.fresh && field.fresh ? v.weight * 0.3 : v.weight
    const block = fitBlock(polygon, field.name, paragraphs(field, v, o), { ...o, fsMin: o.fsMin ?? 14, fsMax: o.fsMax ?? (compact ? 150 : 400) * scale, gap: o.gap ?? (compact ? 11 : 17) * scale })
    if (block && (!best || block.value * weight > best.value)) best = { ...block, value: block.value * weight }
    if (o.rough && best) break
  }
  if (best) return best
  const small = fitBlock(polygon, field.name, [], { ...o, fsMin: 9, fsMax: 20 * scale, gap: 0 })
  if (small) return small
  // Sehr viele Felder auf kleinem Bildschirm: engere Ränder, der Name bleibt.
  const m = flowMargins(compact, scale)
  const tight = { left: m.left / 4, right: m.right / 4, top: m.top / 4, bottom: m.bottom / 4, inner: m.inner / 4 }
  return fitBlock(polygon, field.name, [], { ...o, margins: tight, fsMin: 7, fsMax: 20 * scale, gap: 0 })
}
