// Fluss: ein Feldname und darunter Absätze aus Wörtern, so groß wie möglich in ein schräges Feld gesetzt.
// Jede Zeile beginnt an derselben Kante (am rechten Fensterrand des Handys: endet dort).
// Reine Funktionen ohne DOM; Verfahren und Verhältnisse folgen dem Prototyp.
import type { EntryRef, Target } from '../api-typen.ts'
import type { Polygon, Size } from './engine.ts'
import { DESCENDER, INK_BOTTOM, INK_TOP, hasDescender, type Measure, type Rect } from './satz.ts'

/** Was ein Tipp auf ein Wort oder einen Absatz tut. */
export type Act = { open: EntryRef } | { topic: string } | { target: Target; label: string } | { copy: string }

export interface Word {
  t: string
  /** `t` mit hervorgehobenen Fundstellen. */
  parts?: { t: string; hit: boolean }[]
  /** `code`: Befehl; `aim`: hier landet der Eintrag, wenn man nichts ändert; `here`: hier liegt er schon. */
  look?: 'code' | 'aim' | 'here'
  act?: Act
  /** Satzzeichen direkt hinter dem Wort. */
  after?: string
}

export interface Paragraph {
  words: Word[]
  fs: number
  lh: number
  bold?: boolean
  /** Abstand davor. */
  before?: number
  act?: Act
  /** Höchstens so viele Zeilen, danach „ …“. */
  cut?: number
  /** Gekürzt ohne „ …“, nur das Komma am Ende fällt weg. */
  quiet?: boolean
  /** Mehr Zeilen dürfen es nicht werden, sonst passt der Absatz nicht. */
  most?: number
  /** Steht auf Weiß: Neues. */
  fresh?: boolean
  /** Überschrift: Die Zeilen werden gleichmäßig lang umbrochen. */
  title?: boolean
  /** Nummerierter Schritt: Einzug, in dem die Nummer steht. */
  indent?: number
  number?: number
}

export interface Row {
  x: number
  y: number
  /** `x` ist die rechte Kante der Zeile. */
  right: boolean
  words: Word[]
  p: Paragraph
  /** Platz in der Zeile. */
  room: number
  /** Letzte Zeile eines gekürzten Absatzes. */
  cut: boolean
  /** Nummer vor der ersten Zeile eines Schritts. */
  number?: number
}

export type Obstacle = Rect | { x: number; y: number; r: number }

export interface FlowMargins {
  left: number
  right: number
  top: number
  bottom: number
  /** Abstand zum Nachbarfeld. */
  inner: number
}

export interface FlowOptions {
  size: Size
  measure: Measure
  compact: boolean
  scale: number
  obstacles: Obstacle[]
  margins?: FlowMargins
  /** Untere Grenze für Text, z. B. die Oberkante der Leiste. */
  floor?: number
  fsMin: number
  fsMax: number
  /** Abstand zwischen Name und Text. */
  gap: number
  maxWidth?: number
  /** Größere Fläche, in der Text unter der Leiste weiterlaufen darf. */
  deep?: Polygon | null
  /** Gröber suchen, wenn viele Fassungen verglichen werden. */
  rough?: boolean
}

export interface Block {
  name: { x: number; y: number; fs: number }
  rows: Row[]
  value: number
}

/** Innenabstand der weißen Zeilen in em, links und rechts. */
export const LABEL_PAD = 0.32

export const flowMargins = (compact: boolean, scale: number): FlowMargins =>
  compact
    ? { left: 18 * scale, right: 18 * scale, top: 40 * scale, bottom: 26 * scale, inner: 15 * scale }
    : { left: 40 * scale, right: 40 * scale, top: 36 * scale, bottom: 40 * scale, inner: 30 * scale }

// ---------- Geometrie ----------

/** Halbebene `nx·x + ny·y + d ≥ 0`, schon um den Rand nach innen gerückt. */
export type Edge = [nx: number, ny: number, d: number]

function edgesOf(polygon: Polygon, margin: (a: readonly number[], b: readonly number[]) => number): Edge[] {
  const cx = polygon.reduce((s, p) => s + p[0], 0) / polygon.length
  const cy = polygon.reduce((s, p) => s + p[1], 0) / polygon.length
  const out: Edge[] = []
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length]
    const length = Math.hypot(a[0] - b[0], a[1] - b[1])
    if (length < 0.5) return
    let nx = (a[1] - b[1]) / length
    let ny = (b[0] - a[0]) / length
    let d = -(nx * a[0] + ny * a[1])
    if (nx * cx + ny * cy + d < 0) {
      nx = -nx
      ny = -ny
      d = -d
    }
    out.push([nx, ny, d - margin(a, b)])
  })
  return out
}

/** Freie Strecke eines Zeilenbands; ein Hindernis lässt die breitere Seite übrig. */
export function freeSpan(edges: Edge[], y0: number, y1: number, obstacles: Obstacle[]): [number, number] | null {
  let left = -1e9
  let right = 1e9
  for (const y of [y0, y1])
    for (const [nx, ny, d] of edges) {
      const c = ny * y + d
      if (Math.abs(nx) < 1e-6) {
        if (c < -0.01) return null
        continue
      }
      const x = -c / nx
      if (nx > 0) left = Math.max(left, x)
      else right = Math.min(right, x)
    }
  for (const o of obstacles) {
    let a: number
    let b: number
    if ('r' in o) {
      const dy = Math.max(0, y0 - o.y, o.y - y1)
      if (dy >= o.r) continue
      const half = Math.sqrt(o.r * o.r - dy * dy)
      a = o.x - half
      b = o.x + half
    } else {
      if (y1 < o.y || y0 > o.y + o.h) continue
      a = o.x
      b = o.x + o.w
    }
    if (b < left || a > right) continue
    if (a - left > right - b) right = a
    else left = b
  }
  return right > left ? [left, right] : null
}

// ---------- Wörter ----------

export function wordWidth(word: Word, p: Pick<Paragraph, 'fs' | 'bold'>, measure: Measure): number {
  const bold = !!p.bold
  if (word.look === 'code') {
    const mono = (measure.code ?? ((t: string) => measure.body(t, false)))(word.t) / 100
    return (mono * 0.9 + 0.9 + (word.after ? measure.body(word.after, bold) / 100 : 0)) * p.fs
  }
  if (word.look === 'aim') return (measure.body(word.t, true) / 100 + 0.5) * p.fs
  return (measure.body(word.t + (word.after ?? ''), bold) / 100) * p.fs
}

const space = (p: Paragraph, measure: Measure) => ((measure.body('n n', !!p.bold) - measure.body('nn', !!p.bold)) / 100) * p.fs

export interface Flowed {
  rows: Row[]
  bottom: number
  /** Zeilen am Absatzende mit nur einem kurzen Wort. */
  widows: number
}

/** Setzt Absätze ab `y` an die Kante `x0`; `null`, wenn etwas nicht passt oder eine Zeile schmaler als `minWidth` würde. */
export function flow(edges: Edge[], o: Pick<FlowOptions, 'measure' | 'obstacles' | 'maxWidth'>, x0: number, y: number, paragraphs: Paragraph[], right: boolean, minWidth = 0): Flowed | null {
  const rows: Row[] = []
  let widows = 0
  const maxWidth = o.maxWidth ?? 1e9
  for (const p of paragraphs) {
    y += p.before ?? 0
    let at = 0
    let count = 0
    let longest = 0
    const indent = p.indent ?? 0
    const gap = space(p, o.measure)
    const pad = p.fresh ? 2 * LABEL_PAD * p.fs : 0
    const dots = p.cut && !p.quiet ? (o.measure.body(' …', !!p.bold) / 100) * p.fs : 0
    while (at < p.words.length) {
      const span = freeSpan(edges, y, y + p.lh * 0.86, o.obstacles)
      if (!span || (right ? span[1] < x0 - 0.6 : span[0] > x0 + 0.6)) {
        if (p.cut && at > 1) break
        return null
      }
      const room = Math.min(right ? x0 - span[0] : span[1] - x0, maxWidth) - dots - indent - pad
      if (room < minWidth) return null
      let used = 0
      const words: Word[] = []
      while (at < p.words.length) {
        const w = wordWidth(p.words[at], p, o.measure)
        if (used + w > room) break
        words.push(p.words[at++])
        used += w + gap
      }
      if (!words.length) {
        if (p.cut && at > 1) break
        return null
      }
      count++
      // Rechts steht die Kante fest; nur links rückt eine Folgezeile unter den Text des Schritts.
      rows.push({ x: indent && count > 1 && !right ? x0 + indent : x0, y, right, words, p, room, cut: false, number: count === 1 ? p.number : undefined })
      y += p.lh
      longest = Math.max(longest, used)
      if (at === p.words.length && used < longest * 0.3) widows++
      if (p.most && at < p.words.length && count >= p.most) return null
      if (p.cut && count >= p.cut) break
    }
    if (p.cut && at < p.words.length && rows.length) rows[rows.length - 1].cut = true
  }
  return { rows, bottom: y, widows }
}

const lengthOf = (words: Word[], p: Paragraph, measure: Measure) =>
  words.reduce((sum, w) => sum + wordWidth(w, p, measure), 0) + space(p, measure) * (words.length - 1)

/** Überschriften gleichmäßig umbrechen, im Text kein einzelnes kurzes Wort am Ende. Zeilen werden nur schmaler. */
export function balance(rows: Row[], measure: Measure): Row[] {
  const groups = new Map<Paragraph, Row[]>()
  for (const row of rows) if (!row.p.cut) groups.set(row.p, [...(groups.get(row.p) ?? []), row])
  for (const [p, list] of groups) {
    if (list.length < 2) continue
    if (p.title) {
      const words = list.flatMap((r) => r.words)
      const longest = Math.max(...list.map((r) => lengthOf(r.words, p, measure)))
      const breakAt = (max: number): Word[][] | null => {
        let at = 0
        const out: Word[][] = []
        for (const row of list) {
          const line: Word[] = []
          while (at < words.length && (!line.length || lengthOf([...line, words[at]], p, measure) <= Math.min(row.room, max))) line.push(words[at++])
          if (!line.length || lengthOf(line, p, measure) > row.room + 0.5) return null
          out.push(line)
        }
        return at === words.length ? out : null
      }
      for (const part of [0.5, 0.56, 0.62, 0.68, 0.74, 0.8, 0.86, 0.93]) {
        const found = breakAt(longest * part)
        if (!found) continue
        list.forEach((row, i) => (row.words = found[i]))
        break
      }
      continue
    }
    const last = list[list.length - 1]
    const above = list[list.length - 2]
    const moved = above.words[above.words.length - 1]
    if (last.words.length === 1 && !last.words[0].look && last.words[0].t.length < 14 && above.words.length > 2 && !moved.look && lengthOf([moved, last.words[0]], p, measure) <= last.room) {
      above.words = above.words.slice(0, -1)
      last.words = [moved, ...last.words]
    }
  }
  return rows
}

// ---------- Name samt Text ----------

/** Setzt den Text unter den Namen: ab `x`, `y`, höchstens bis `bottom`. `deep` gilt unterhalb der Leiste. */
export type Arrange = (edges: Edge[], x: number, y: number, bottom: number, right: boolean, deep: Edge[] | null) => Flowed | null

interface Found extends Block {
  top: number
  bottom: number
}

type PrepareOptions = Pick<FlowOptions, 'size' | 'measure' | 'compact' | 'scale' | 'obstacles' | 'margins' | 'floor' | 'gap' | 'deep'>

/**
 * Bereitet ein Feld vor. Die Antwort sucht für eine Größe des Namens den besten Platz: Bewertet wird die
 * Fläche des Namens, dazu ein Aufschlag für Lagen an den Außenkanten. `null`, wenn der Text nicht passt.
 */
export function prepare(polygon: Polygon, name: string, o: PrepareOptions): (fs: number, steps: number, arrange: Arrange | null) => Found | null {
  if (polygon.length < 3) return () => null
  const { width, height } = o.size
  const m = o.margins ?? flowMargins(o.compact, o.scale)
  const floor = o.floor ?? height
  const touches = { left: false, right: false, top: false, bottom: false }
  const on = (a: readonly number[], b: readonly number[], axis: 0 | 1, value: number) =>
    Math.abs(a[axis] - value) < 0.5 && Math.abs(b[axis] - value) < 0.5
  const inset = (count: boolean) => (a: readonly number[], b: readonly number[]) => {
    const side = on(a, b, 0, 0) ? 'left' : on(a, b, 0, width) ? 'right' : on(a, b, 1, 0) ? 'top' : on(a, b, 1, height) ? 'bottom' : null
    if (!side) return m.inner
    if (count && Math.hypot(a[0] - b[0], a[1] - b[1]) > 90 * o.scale) touches[side] = true
    return m[side] + (side === 'bottom' ? height - floor : 0)
  }
  const deep = o.deep ? edgesOf(o.deep, inset(false)) : null
  const edges = edgesOf(polygon, inset(true))
  const right = o.compact && touches.right && !touches.left
  const ys = polygon.map((p) => p[1])
  const top = Math.max(Math.min(...ys), 0) + (touches.top ? m.top : 0)
  const bottom = Math.min(Math.max(...ys), floor) - (touches.bottom || floor < height ? m.bottom : 0)
  const descends = hasDescender(name)
  const side = o.measure.bearings?.(name) ?? { left: 0, right: 0 }
  // Die Tinte steht an der Kante, nicht der Kasten des Worts.
  const nameWidth = (o.measure.name(name) - side.left - side.right) / 100
  const cap = INK_BOTTOM - INK_TOP

  return (fs, steps, arrange) => {
    const w = nameWidth * fs
    const h = cap * fs
    const tail = descends ? DESCENDER * fs : 0
    const gap = Math.max(o.gap, tail + o.gap * 0.45)
    let best: Found | null = null
    const test = (y: number) => {
      const span = freeSpan(edges, y, y + h + tail, o.obstacles)
      if (!span || span[1] - span[0] < w) return
      const free = span[1] - span[0] - w
      for (const u of right ? [1] : free < 2 ? [0] : steps < 6 ? [0, 0.5, 1] : [0, 0.17, 0.33, 0.5, 0.67, 0.83, 1]) {
        const x = span[0] + free * u
        const text = arrange
          ? arrange(edges, right ? span[1] : x, y + h + gap, bottom + 6, right, deep)
          : { rows: [], bottom: y + h + tail, widows: 0 }
        if (!text || text.bottom > bottom + 6) continue
        // Name und Text sollen beieinander stehen.
        const leap = text.rows.length ? Math.max(0, text.rows[0].y - y - h - gap - 4) : 0
        const value =
          w *
          h *
          (1 - 0.03 * text.rows.length - 0.08 * text.widows) *
          (1 - Math.min(0.6, (leap / height) * 1.6)) *
          (1 +
            (touches.left && Math.abs(x - m.left) < 1 ? 0.14 : 0) +
            (touches.top && Math.abs(y - m.top) < 1 ? 0.14 : 0) +
            (touches.bottom && !touches.top && Math.abs(text.bottom - bottom) < 3 ? 0.1 : 0) +
            (touches.right && !touches.left && Math.abs(x + w - width + m.right) < 1 ? 0.06 : 0))
        if (!best || value > best.value) best = { value, name: { x: x - (side.left / 100) * fs, y: y - INK_TOP * fs, fs }, rows: text.rows, top: y, bottom: text.bottom }
      }
    }
    for (let i = 0; i <= steps; i++) test(top + ((bottom - h - top) * i) / steps)
    if (touches.bottom) {
      test(bottom - h * 1.5)
      // Text bis an die untere Kante schieben.
      for (let i = 0; i < 3 && best; i++) test(bottom - ((best as Found).bottom - (best as Found).top))
    }
    return best
  }
}

/** Größter Name mit allen Absätzen in einem Feld; `null`, wenn der Text nicht hineinpasst. */
export function fitBlock(polygon: Polygon, name: string, paragraphs: Paragraph[], o: FlowOptions): Block | null {
  const place = prepare(polygon, name, o)
  const arrange: Arrange | null = paragraphs.length ? (edges, x, y, _bottom, right) => flow(edges, o, x, y, paragraphs, right) : null
  const probe = (fs: number, steps: number) => place(fs, steps, arrange)
  const steps = o.rough ? 5 : 12
  if (!probe(o.fsMin, steps)) return null
  let low = o.fsMin
  let high = o.fsMax
  if (probe(high, steps)) low = high
  else
    for (let i = 0; i < (o.rough ? 5 : 8); i++) {
      const middle = (low + high) / 2
      if (probe(middle, steps)) low = middle
      else high = middle
    }
  let best: Block | null = null
  for (const q of o.rough ? [1] : [1, 0.97, 0.94, 0.9]) {
    const found = probe(Math.max(o.fsMin, low * q), steps * 2)
    if (found && (!best || found.value > best.value)) best = found
  }
  best ??= probe(low, steps)
  if (best) balance(best.rows, o.measure)
  return best
}
