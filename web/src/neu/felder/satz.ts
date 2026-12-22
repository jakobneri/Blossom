// Satz: Größe und Lage von Feldname und Textzeilen in einem Keil. Reine Funktionen ohne DOM.
// Vorlage ist der Prototyp (Namen füllen ihr Feld, Text läuft darunter an derselben Kante);
// Maße kommen aus docs/neu/design.md.
import type { Point, Polygon, Size } from './engine.ts'

export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

/** Schriftbreiten bei 100 px Schriftgröße; die Breite wächst linear mit der Größe. */
export interface Measure {
  name(text: string): number
  body(text: string, bold: boolean): number
}

export interface Margins {
  /** Abstand zum Fensterrand. */
  edge: number
  /** Abstand zum Nachbarfeld. */
  neighbour: number
}

export interface Keepout {
  center: Point
  radius: number
}

export interface Line {
  text: string
  kind: 'new' | 'topics'
  x: number
  y: number
  fs: number
  lh: number
}

export interface Placed {
  name: { x: number; y: number; fs: number }
  lines: Line[]
  /** Vergleichswert: je größer, desto besser. */
  value: number
}

export interface FieldText {
  name: string
  /** Neue Einträge; 0 = keine Zeile dafür. */
  fresh: number
  freshText: (count: number) => string
  topics: string[]
}

export interface FitOptions {
  size: Size
  margins: Margins
  keepout: Keepout
  measure: Measure
  compact: boolean
  /** Maßstab aus `scaleOf`. */
  scale: number
  /** Kleinste und größte Größe des Namens. */
  fsMin?: number
  fsMax?: number
}

/** Tinte der Großbuchstaben liegt bei Heros zwischen 0,13 und 0,85 der Zeile (Zeilenhöhe 1). */
export const INK_TOP = 0.13
export const INK_BOTTOM = 0.85
const DESCENDER = 0.2
const ELLIPSIS = ' …'
/** Innenabstand des weißen Hinweises „N neu“ in em, links und rechts. */
export const LABEL_PAD = 0.32

const lerp = (a: number, b: number, t: number) => a + (b - a) * t

export const hasDescender = (name: string) => /[gjpqyçß,;]/.test(name)

// ---------- Geometrie ----------

interface Wall {
  a: Point
  b: Point
  length: number
  margin: number
}

/** Kanten des Vielecks mit ihrem Mindestabstand: am Fensterrand `edge`, sonst `neighbour`. */
export function walls(polygon: Polygon, size: Size, margins: Margins): Wall[] {
  const on = (a: Point, b: Point, axis: 0 | 1, value: number) =>
    Math.abs(a[axis] - value) < 0.5 && Math.abs(b[axis] - value) < 0.5
  return polygon.map((a, i) => {
    const b = polygon[(i + 1) % polygon.length]
    const window = on(a, b, 0, 0) || on(a, b, 0, size.width) || on(a, b, 1, 0) || on(a, b, 1, size.height)
    return { a, b, length: Math.hypot(b[0] - a[0], b[1] - a[1]), margin: window ? margins.edge : margins.neighbour }
  })
}

function orientation(polygon: Polygon): number {
  let twice = 0
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length]
    twice += a[0] * b[1] - b[0] * a[1]
  })
  return twice >= 0 ? 1 : -1
}

/** Liegt das Rechteck im Vieleck mit Rand und außerhalb der Sperrzone? Das Vieleck ist konvex. */
export function rectFits(rect: Rect, walls: Wall[], sign: number, keepout: Keepout): boolean {
  const corners: Point[] = [
    [rect.x, rect.y],
    [rect.x + rect.w, rect.y],
    [rect.x + rect.w, rect.y + rect.h],
    [rect.x, rect.y + rect.h],
  ]
  for (const wall of walls) {
    if (wall.length < 1e-6) continue
    const dx = wall.b[0] - wall.a[0]
    const dy = wall.b[1] - wall.a[1]
    for (const p of corners) {
      // Im Uhrzeigersinn auf dem Bildschirm (y nach unten) liegt das Innere rechts der Kante.
      const distance = (sign * (dx * (p[1] - wall.a[1]) - dy * (p[0] - wall.a[0]))) / wall.length
      if (distance < wall.margin) return false
    }
  }
  const nx = Math.min(Math.max(keepout.center[0], rect.x), rect.x + rect.w)
  const ny = Math.min(Math.max(keepout.center[1], rect.y), rect.y + rect.h)
  return Math.hypot(nx - keepout.center[0], ny - keepout.center[1]) >= keepout.radius
}

// ---------- Text ----------

interface Variant {
  /** Faktor auf die Größe des Namens: Text ist mehr wert als die letzten Prozent Schrift. */
  weight: number
  fresh: boolean
  /** Höchstzahl der Zeilen mit Themen. */
  topicLines: number
  /** Nur die Zahl der neuen Einträge statt eines Satzes. */
  short?: boolean
}

const VARIANTS = (compact: boolean): Variant[] => [
  { weight: 1, fresh: true, topicLines: compact ? 2 : 3 },
  { weight: 0.7, fresh: true, topicLines: 2 },
  { weight: 0.6, fresh: true, topicLines: 1 },
  { weight: 0.5, fresh: true, topicLines: 0 },
  { weight: 0.34, fresh: true, topicLines: 0, short: true },
  { weight: 0.25, fresh: false, topicLines: 0 },
]

/** Größen aus design.md: Rechner 23/20 px, Handy 16/15 px, Zeilenhöhe 1,6. */
function bodySizes(compact: boolean, scale: number) {
  const fresh = (compact ? 16 : 23) * scale
  const topics = (compact ? 15 : 20) * scale
  return { fresh, topics, freshLh: Math.round(fresh * 1.6), topicsLh: Math.round(topics * 1.4) }
}

/** Längste Breite ab `x`, in der das Rechteck noch passt; 0, wenn schon die Mindestbreite nicht passt. */
function freeWidth(x: number, y: number, h: number, max: number, min: number, ok: (r: Rect) => boolean): number {
  if (!ok({ x, y, w: min, h })) return 0
  if (ok({ x, y, w: max, h })) return max
  let low = min
  let high = max
  for (let i = 0; i < 12; i++) {
    const middle = (low + high) / 2
    if (ok({ x, y, w: middle, h })) low = middle
    else high = middle
  }
  return low
}

/** Themen auf Zeilen verteilen; die letzte Zeile endet mit „ …“, wenn etwas übrig bleibt. */
function wrapTopics(
  topics: string[],
  widths: number[],
  fs: number,
  measure: Measure,
): { text: string; width: number }[] | null {
  const items = topics.map((t, i) => (i < topics.length - 1 ? `${t},` : t))
  const lines: { text: string; width: number }[] = []
  let at = 0
  for (let n = 0; n < widths.length && at < items.length; n++) {
    let line = ''
    let used = 0
    while (at < items.length) {
      const next = line ? `${line} ${items[at]}` : items[at]
      const width = (measure.body(next, false) * fs) / 100
      if (width > widths[n]) break
      line = next
      used = width
      at++
    }
    if (!line) return null
    lines.push({ text: line, width: used })
  }
  if (at < items.length && lines.length) {
    const last = lines[lines.length - 1]
    let text = last.text.replace(/,$/, '')
    while (text.includes(' ') && (measure.body(text + ELLIPSIS, false) * fs) / 100 > widths[lines.length - 1]) {
      text = text.slice(0, text.lastIndexOf(' ')).replace(/,$/, '')
    }
    last.text = text + ELLIPSIS
  }
  return lines.length ? lines : null
}

/**
 * Größter Name samt Text in einem Keil. Der Name steht links oben im freien Raum, Zeilen darunter
 * an derselben Kante. Wird es eng, fällt zuerst Text weg, nie der Name.
 */
export function fitField(polygon: Polygon, field: FieldText, o: FitOptions): Placed | null {
  if (polygon.length < 3) return null
  const sign = orientation(polygon)
  const wall = walls(polygon, o.size, o.margins)
  const ok = (r: Rect) => rectFits(r, wall, sign, o.keepout)
  const xs = polygon.map((p) => p[0])
  const ys = polygon.map((p) => p[1])
  const box = { left: Math.min(...xs), right: Math.max(...xs), top: Math.min(...ys), bottom: Math.max(...ys) }
  const sizes = bodySizes(o.compact, o.scale)
  const nameWidth = o.measure.name(field.name) / 100
  const descender = hasDescender(field.name) ? DESCENDER : 0
  const inkHeight = INK_BOTTOM - INK_TOP + descender
  const gap = (o.compact ? 11 : 17) * o.scale
  const wide = (o.compact ? 24 : 42) * sizes.topics
  const fsMin = o.fsMin ?? 14
  const fsMax = o.fsMax ?? (o.compact ? 150 : 400) * o.scale

  const place = (fs: number, v: Variant): Placed | null => {
    const w = nameWidth * fs
    const h = inkHeight * fs
    if (w > box.right - box.left || h > box.bottom - box.top) return null
    const freshText = v.fresh && field.fresh > 0 ? (v.short ? `${field.fresh}` : field.freshText(field.fresh)) : ''
    const topicLines = field.topics.length ? v.topicLines : 0
    let best: Placed | null = null
    const rows = 18
    const cols = 7
    for (let r = 0; r <= rows; r++) {
      const y = lerp(box.top, box.bottom - h, r / rows)
      for (let c = 0; c <= cols; c++) {
        const x = lerp(box.left, box.right - w, c / cols)
        if (!ok({ x, y, w, h })) continue
        const lines: Line[] = []
        let cursor = y + h + gap
        let failed = false
        if (freshText) {
          const lw = (o.measure.body(freshText, true) * sizes.fresh) / 100 + 2 * LABEL_PAD * sizes.fresh
          if (!ok({ x, y: cursor, w: lw, h: sizes.freshLh })) failed = true
          else lines.push({ text: freshText, kind: 'new', x, y: cursor, fs: sizes.fresh, lh: sizes.freshLh })
          cursor += sizes.freshLh + 4 * o.scale
        }
        if (!failed && topicLines > 0) {
          const widths: number[] = []
          for (let n = 0; n < topicLines; n++) {
            const free = freeWidth(x, cursor + n * sizes.topicsLh, sizes.topicsLh, wide, sizes.topics * 4, ok)
            if (!free) break
            widths.push(free)
          }
          const wrapped = widths.length ? wrapTopics(field.topics, widths, sizes.topics, o.measure) : null
          if (!wrapped) failed = true
          else
            wrapped.forEach((l, n) =>
              lines.push({ text: l.text, kind: 'topics', x, y: cursor + n * sizes.topicsLh, fs: sizes.topics, lh: sizes.topicsLh }),
            )
        }
        if (failed) continue
        const value = fs * v.weight * (1 + (x - box.left < 1 ? 0.04 : 0)) - (y - box.top) * 0.002 - (x - box.left) * 0.001
        if (!best || value > best.value) best = { name: { x, y: y - INK_TOP * fs, fs }, lines, value }
      }
    }
    return best
  }

  let result: Placed | null = null
  for (const v of VARIANTS(o.compact)) {
    // Neues nicht verschweigen: ohne Zeile dafür zählt die Variante weniger.
    const penalty = field.fresh > 0 && !v.fresh ? 0.3 : 1
    if (!place(fsMin, v)) continue
    let low = fsMin
    let high = fsMax
    if (place(high, v)) low = high
    else
      for (let i = 0; i < 12; i++) {
        const middle = (low + high) / 2
        if (place(middle, v)) low = middle
        else high = middle
      }
    const found = place(low, v)
    if (found) {
      const scored = { ...found, value: found.name.fs * v.weight * penalty }
      if (!result || scored.value > result.value) result = scored
    }
  }
  if (result) return result
  if (result || (field.fresh === 0 && field.topics.length === 0 && o.fsMin !== undefined)) return result
  // Notlösung: nur der Name, so klein wie nötig.
  const bare: FieldText = { ...field, fresh: 0, topics: [] }
  const small = fitField(polygon, bare, { ...o, fsMin: 9, fsMax: 20 * o.scale })
  if (small || o.margins.edge < 4) return small
  // Letzter Ausweg bei sehr vielen Feldern auf kleinem Bildschirm: engere Ränder, der Name bleibt.
  const tight = { edge: Math.max(2, o.margins.edge / 4), neighbour: Math.max(2, o.margins.neighbour / 4) }
  return fitField(polygon, bare, { ...o, margins: tight, fsMin: 7, fsMax: 20 * o.scale })
}

/** Name in einem schmalen Keil des Fächers: so groß, wie der Keil an seiner Stelle hoch ist. */
export function fitName(polygon: Polygon, name: string, o: FitOptions): Placed | null {
  return fitField(polygon, { name, fresh: 0, freshText: () => '', topics: [] }, { ...o, fsMin: 9, fsMax: 40 * o.scale })
}
