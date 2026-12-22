// Geometrie und Texte der Suche: Der Punkt wird zur Leiste, jedes Feld nimmt Fläche nach seinen Treffern.
import type { EntryDetail, FieldSearch, EntryHit } from '../api-typen.ts'
import { fanBounds, fanHeight, rotate, splitByArea, type Frame, type Point, type Size } from './engine.ts'
import type { HitBlock, Measure } from './satz.ts'

/** Mittelpunkt, Breite, Höhe und Eckenradius der Leiste. */
export interface Bar {
  x: number
  y: number
  w: number
  h: number
  r: number
}

export interface BarContent {
  value: string
  /** Beschriftung der Knöpfe rechts; sie bestimmen, wie viel Platz der Text hat. */
  buttons: string[]
  /** Zeile über dem Text: Frage oder Fehler. */
  line: boolean
  /** Es wird ein Ziel gewählt: Die Leiste filtert dann nur Themen. */
  picking: boolean
}

export interface BarSize {
  w: number
  h: number
  /** Zeilen im Textfeld. */
  lines: number
}

function countLines(value: string, width: number, fs: number, measure: Measure): number {
  const wide = (t: string) => (measure.body(t, true) * fs) / 100
  return value.split('\n').reduce((sum, line) => {
    let used = 0
    let n = 1
    for (const word of line.split(/(?<=[\s-])/)) {
      if (used && used + wide(word.trimEnd()) > width) {
        n++
        used = 0
      }
      used += wide(word)
    }
    return sum + n
  }, 0)
}

/** Größe der Leiste: Sie wächst mit dem Text, am Handy stehen die Knöpfe in einer eigenen Zeile. */
export function barSize(content: BarContent, size: Size, compact: boolean, scale: number, measure: Measure): BarSize {
  const { value, buttons, line, picking } = content
  if (compact) {
    const lines = value ? Math.min(6, countLines(value, size.width - 60 * scale, 20 * scale, measure)) : 1
    return { w: size.width - 16 * scale, h: (60 + (lines - 1) * 27 + (value && !picking ? 50 : 0) + (line ? 34 : 0)) * scale, lines }
  }
  const beside = buttons.reduce((sum, b) => sum + (measure.body(b, true) * 20 * scale) / 100 + 46 * scale, 70 * scale)
  const first = (measure.body(value.split('\n')[0], true) * 36 * scale) / 100
  const most = size.width - 80
  const w = picking ? Math.min(820 * scale, most) : Math.min(Math.max(first + beside, 760 * scale), 1060 * scale, most)
  const lines = value ? Math.min(8, countLines(value, w - beside, 36 * scale, measure)) : 1
  return { w, h: (92 + (lines - 1) * 46 + (line ? 36 : 0)) * scale, lines }
}

export interface SearchLayout {
  frame: Frame
  bar: Bar
  /** Darunter steht kein Text: am Handy die Oberkante der Leiste, sonst der untere Rand. */
  floor: number
}

/**
 * Rechner: Punkt in der Mitte, Leiste darum. Handy: Leiste unten, die Felder laufen von ihrem linken Ende
 * aus nach oben; mit `fan` liegt das Feld `lead` groß darüber und die anderen als Fächer am Rand der Leiste.
 */
export function searchLayout(weights: number[], lead: number, fan: boolean, box: BarSize, size: Size, compact: boolean, scale: number): SearchLayout {
  const { width, height } = size
  const r = Math.min(box.h / 2, (compact ? 30 : 46) * scale)
  if (!compact) {
    const dot: Point = [width * 0.5, height * 0.53]
    return {
      frame: { dot, radius: 46 * scale, bounds: splitByArea(dot, size, -1.62, weights) },
      bar: { x: dot[0], y: dot[1], w: box.w, h: box.h, r },
      floor: height,
    }
  }
  const top = height - 10 * scale - box.h
  const bar = { x: width / 2, y: top + box.h / 2, w: box.w, h: box.h, r }
  if (fan && lead >= 0) {
    const dot: Point = [width / 2, top - 26 * scale]
    const high = fanHeight(weights.length, true, scale) + 20 * scale
    return { frame: { dot, radius: 30 * scale, bounds: fanBounds(dot, lead, weights.length, width, top, high) }, bar, floor: top }
  }
  const dot: Point = [38 * scale, bar.y]
  const first = lead >= 0 ? lead : weights.indexOf(Math.max(...weights))
  const ordered = weights.map((_, j) => weights[(first + j) % weights.length])
  return { frame: { dot, radius: 30 * scale, bounds: rotate(splitByArea(dot, { width, height: bar.y }, Math.PI, ordered), first) }, bar, floor: top }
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
