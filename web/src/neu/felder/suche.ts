// Geometrie und Texte der Suche: Der Punkt wird zur Leiste, jedes Feld nimmt Fläche nach seinen Treffern.
import type { EntryDetail, FieldSearch, EntryHit } from '../api-typen.ts'
import { splitByArea, type Frame, type Point, type Size } from './engine.ts'
import type { HitBlock } from './satz.ts'

/** Mittelpunkt, Breite und Höhe der Leiste. */
export interface Bar {
  x: number
  y: number
  w: number
  h: number
}

export interface SearchLayout {
  frame: Frame
  /** Fläche, auf der die Felder liegen; am Handy endet sie über der Leiste. */
  area: Size
  bar: Bar
}

/** Rechner: Punkt in der Mitte, Leiste darum. Handy: Leiste unten, Felder laufen von ihrem linken Ende aus nach oben. */
export function searchLayout(parts: number[], size: Size, compact: boolean, scale: number): SearchLayout {
  const { width, height } = size
  if (!compact) {
    const h = 76 * scale
    const dot: Point = [width * 0.5, height * 0.53]
    return {
      frame: { dot, radius: h / 2, bounds: splitByArea(dot, size, -1.62, parts) },
      area: size,
      bar: { x: dot[0], y: dot[1], w: Math.min(width * 0.52, 1040 * scale), h },
    }
  }
  const h = 58 * scale
  const y = height - 10 * scale - h / 2
  const dot: Point = [38 * scale, y]
  const area = { width, height: y }
  return {
    frame: { dot, radius: h / 2, bounds: splitByArea(dot, area, Math.PI, parts) },
    area,
    bar: { x: width / 2, y, w: width - 16 * scale, h },
  }
}

const escape = (word: string) => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

/** Fundstellen in `**…**` fassen. */
export function highlight(value: string, words: string[]): string {
  const list = words.filter((w) => w.length > 1)
  if (!list.length) return value
  return value.replace(new RegExp(`(${list.map(escape).join('|')})`, 'gi'), '**$1**')
}

export const queryWords = (query: string) => query.toLowerCase().split(/\s+/).filter(Boolean)

const strip = (markdown: string) =>
  markdown
    .replace(/\[\[([^\]]+)\]\]/g, '$1')
    .replace(/^\d+\.\s+/gm, '')
    .replace(/[*`]/g, '')
    .replace(/\s+/g, ' ')
    .trim()

/** Treffer eines Felds als Blöcke; der beste Treffer steht, falls er hier liegt, zuerst und mit ganzem Text. */
export function hitBlocks(search: FieldSearch, field: string): HitBlock[] {
  const words = queryWords(search.query)
  const group = search.groups.find((g) => g.field === field)
  const blocks: HitBlock[] = []
  const best: EntryDetail | null = search.best
  if (best && best.placement?.field === field)
    blocks.push({ title: highlight(best.title, words), text: highlight(strip(best.text), words), ref: { kind: best.kind, id: best.id }, best: true })
  for (const h of (group?.hits ?? []) as EntryHit[]) {
    if (best && h.id === best.id) continue
    blocks.push({ title: highlight(h.title, words), text: h.snippet, ref: { kind: h.kind, id: h.id } })
  }
  return blocks
}
