// Treffer der Suche in den Feldern: Name, Überschriften, Auszüge und Befehle, so groß wie sie passen.
// Reine Funktionen ohne DOM; Verfahren und Verhältnisse folgen dem Prototyp.
import type { FieldSearch } from '../api-typen.ts'
import { area, type Polygon } from './engine.ts'
import { balance, fitBlock, flow, prepare, type Act, type Arrange, type Block, type Flowed, type FlowOptions, type Paragraph, type Row, type Word } from './fluss.ts'
import type { Rect } from './satz.ts'

export interface Hit {
  title: Word[]
  text: Word[]
  steps: Word[][]
  act: Act
}

// ---------- Wörter ----------

const escape = (word: string) => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

export const queryWords = (query: string) => query.toLowerCase().split(/\s+/).filter((w) => w.length > 1)

/** Fundstellen in einem Wort. */
export function parts(t: string, found: string[]): Word['parts'] {
  if (!found.length) return undefined
  const list = t.split(new RegExp(`(${found.map(escape).join('|')})`, 'gi'))
  return list.length > 1 ? list.map((piece, i) => ({ t: piece, hit: i % 2 === 1 })).filter((p) => p.t) : undefined
}

/** Text in Wörter zerlegt. `Befehle` bleiben ganz und kopieren beim Antippen; ein Satzzeichen dahinter bleibt an ihnen. */
export function toWords(source: string, found: string[]): Word[] {
  // Vom Server markierte Stellen (`**…**`) gelten zusätzlich, auch wenn sie anders lauten als die Eingabe.
  const marked = [...source.matchAll(/\*\*([^*]+)\*\*/g)].flatMap((m) => queryWords(m[1]))
  const all = [...new Set([...found, ...marked])].sort((a, b) => b.length - a.length)
  const plain = source.replace(/\[\[([^\]]+)\]\]/g, '$1').replace(/\*\*/g, '')
  return plain.split('`').flatMap((piece, i, list): Word[] => {
    if (i % 2 && i < list.length - 1) {
      const after = /^[^\s]+/.exec(list[i + 1])?.[0]
      return [{ t: piece, look: 'code', act: { copy: piece }, after }]
    }
    return (i ? piece.replace(/^[^\s]+/, '') : piece)
      .split(/\s+/)
      .filter(Boolean)
      .map((t) => ({ t, parts: parts(t, all) }))
  })
}

/** Treffer eines Felds; der beste Treffer steht, falls er hier liegt, zuerst und mit ganzem Text und Schritten. */
export function hitsOf(search: FieldSearch, field: string): Hit[] {
  const found = queryWords(search.query)
  const out: Hit[] = []
  const best = search.best
  if (best && best.placement?.field === field) {
    const lines = best.text.split('\n').filter((l) => l.trim())
    const step = /^\d+\.\s+/
    out.push({
      title: toWords(best.title, found),
      text: toWords(lines.filter((l) => !step.test(l)).join(' '), found),
      steps: lines.filter((l) => step.test(l)).map((l) => toWords(l.replace(step, ''), found)),
      act: { open: { kind: best.kind, id: best.id } },
    })
  }
  for (const h of search.groups.find((g) => g.field === field)?.hits ?? []) {
    if (h.id === best?.id) continue
    out.push({ title: toWords(h.title, found), text: toWords(h.snippet.replace(/\n(\d+\.\s+)?/g, ' '), found), steps: [], act: { open: { kind: h.kind, id: h.id } } })
  }
  return out
}

// ---------- Lage ----------

type Options = Pick<FlowOptions, 'size' | 'measure' | 'compact' | 'scale' | 'obstacles' | 'margins' | 'floor'> & {
  textScale: number
  /** Die Leiste mit Abstand; Treffer rutschen darunter, wenn sie daneben zu schmal würden. */
  bar: Rect
}

/** Treffer untereinander. */
const stacked =
  (hits: Paragraph[][], o: Options, maxWidth: number, minWidth: number, gap: number): Arrange =>
  (edges, x, y, bottom, right, deep) => {
    const rows: Row[] = []
    let widows = 0
    const below = o.bar.y + o.bar.h + 1
    for (let n = 0; n < hits.length; n++) {
      const set = (at: number): Flowed | null => {
        const under = deep && at >= below
        const r = at < y ? null : flow(under ? deep : edges, { ...o, maxWidth }, x, at, hits[n], right, minWidth)
        return r && r.bottom <= bottom ? r : null
      }
      const at = y + (n ? gap : 0)
      let r = set(at)
      if (!r || (n && at < below && r.bottom > o.bar.y)) r = set(below) ?? r
      if (!r) return null
      rows.push(...r.rows)
      widows += r.widows
      y = r.bottom
    }
    return { rows, bottom: y, widows }
  }

/** Treffer nebeneinander in Spalten. */
const columns =
  (hits: Paragraph[][], o: Options, width: number, gap: number): Arrange =>
  (edges, x, y, bottom) => {
    for (const at of [y, o.bar.y + o.bar.h + 1]) {
      if (at < y) continue
      const set = hits.map((h, n) => flow(edges, { ...o, maxWidth: width }, x + n * (width + gap), at, h, false, width * 0.8))
      if (set.every((r) => r && r.bottom <= bottom))
        return { rows: set.flatMap((r) => r!.rows), bottom: Math.max(...set.map((r) => r!.bottom)), widows: 0 }
    }
    return null
  }

interface Variant {
  count: number
  /** Größe des Texts und des Namens, 1 = voll. */
  text: number
  name: number
  /** Spaltenbreite; 0 = untereinander. */
  column: number
  titles: boolean
  steps: boolean
  score: number
}

/** Alle Fassungen, die schönste zuerst: wie viele Treffer, wie groß, mit oder ohne Text und Schritte, unter- oder nebeneinander. */
function variants(hits: Hit[], lead: boolean, o: Options, nameMax: number): Variant[] {
  const { compact, scale } = o
  const list: Variant[] = []
  for (let count = Math.min(hits.length, lead ? 3 : 2); count >= 1; count--)
    for (const text of [1, 0.9, 0.8, 0.72, 0.64])
      for (const name of [1, 0.8, 0.64, 0.5]) {
        if (nameMax * name < (compact ? 24 : 40) * scale) continue
        for (const column of compact || count < 2 ? [0] : [0, 420 * scale, 350 * scale])
          for (const titles of [false, true])
            for (const steps of lead && hits[0].steps.length && !column && !titles ? [true, false] : [false])
              list.push({
                count,
                text,
                name,
                column,
                titles,
                steps,
                score: count * 0.55 + text * 1.7 + name * 0.7 - (titles ? 1.6 : 0) + (steps ? (compact ? 0.5 : 1) : 0) + (column ? (count === 3 ? 0.55 : -0.2) : 0),
              })
      }
  return list.sort((a, b) => b.score - a.score)
}

/** Kein Feld hält das Tippen länger auf; danach steht nur der Name da. */
const BUDGET_MS = 140

/**
 * Name und Treffer eines Felds. `polygons`: konvexe Ausschnitte; `deep`: die Fläche unter der Leiste, wenn
 * das Feld sie ganz einnimmt.
 */
export function fitHits(polygons: Polygon[], deep: Polygon | null, name: string, hits: Hit[], lead: boolean, o: Options): Block | null {
  const { compact, scale, textScale: T } = o
  if (!polygons.length) return null
  if (hits.length) {
    const titleSize = (compact ? (lead ? 27 : 20) : lead ? 50 : 34) * T
    const textSize = (compact ? (lead ? 18 : 16.5) : lead ? 27 : 22) * T
    const nameMax = (compact ? (lead ? 54 : 32) : lead ? 128 : 74) * scale
    const probes = polygons.map((p) => prepare(p, name, { ...o, deep, gap: (compact ? 11 : lead ? 26 : 20) * scale }))
    const until = performance.now() + BUDGET_MS
    for (const v of variants(hits, lead, o, nameMax)) {
      if (performance.now() > until) break
      const f1 = Math.max((compact ? 15.5 : 20) * T, v.text * titleSize)
      const f2 = Math.max((compact ? 14.5 : 18) * T, v.text * textSize)
      const f3 = Math.max((compact ? 14.5 : 18) * T, f2 * 0.84)
      const blocks = hits.slice(0, v.count).map((h, n): Paragraph[] => [
        { words: h.title, fs: f1, lh: f1 * 1.16, bold: true, title: true, act: h.act },
        ...(v.titles || !h.text.length ? [] : [{ words: h.text, fs: f2, lh: f2 * 1.4, before: f1 * 0.14, act: h.act }]),
        ...(v.steps && !n
          ? h.steps.map((words, i): Paragraph => ({ words, fs: f3, lh: f3 * 1.42, before: f3 * (i ? 0.38 : 0.5), indent: f3 * 1.55, number: i + 1, act: h.act }))
          : []),
      ])
      const arrange = v.column
        ? columns(blocks, o, v.column, 44 * scale)
        : stacked(blocks, o, (compact ? 330 : lead ? 620 : 540) * scale, (compact ? 105 : lead ? 300 : 230) * scale, f1 * 0.55)
      let best: Block | null = null
      for (const probe of probes) {
        const found = probe(nameMax * v.name, lead ? 9 : 14, arrange)
        if (found && (!best || found.value > best.value)) best = found
      }
      if (best) {
        balance(best.rows, o.measure)
        return best
      }
    }
  }
  const wide = polygons.reduce((a, b) => (area(b) > area(a) ? b : a))
  return fitBlock(wide, name, [], { ...o, fsMin: (compact ? 11 : 17) * scale, fsMax: (compact ? 24 : 46) * scale, gap: 0 })
}
