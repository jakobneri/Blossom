// Satz: Größe und Lage von Feldname und Textzeilen in einem Keil. Reine Funktionen ohne DOM.
// Vorlage ist der Prototyp (Namen füllen ihr Feld, Text läuft darunter an derselben Kante);
// Maße kommen aus docs/neu/design.md.
import type { EntryRef } from '../api-typen.ts'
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
  code?(text: string): number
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
  /** Zusätzlich frei zu halten, z. B. die Leiste der Suche (mit Abstand). */
  rect?: Rect
}

export interface Line {
  /** Öffnet diesen Eintrag. */
  ref?: EntryRef
  /** `x` ist dann der rechte Rand der Zeile. */
  right?: boolean
  text: string
  kind: 'new' | 'topics' | 'hit-title' | 'hit-best-title' | 'hit-text'
  /** Text mit hervorgehobenen Stellen (Suchtreffer); ersetzt `text` beim Zeichnen. */
  parts?: { t: string; hit: boolean }[]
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
  /** Titel der neuesten neuen Einträge (`Field.newest`), neuester zuerst. */
  newest?: { title: string; ref: EntryRef }[]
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
  /** `left` oder `right` erzwingt die Ausrichtung; sonst gilt am Handy rechts, wo ein Feld nur am rechten Rand liegt. */
  align?: 'left' | 'right'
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
  if (keepout.rect) {
    const k = keepout.rect
    if (rect.x < k.x + k.w && rect.x + rect.w > k.x && rect.y < k.y + k.h && rect.y + rect.h > k.y) return false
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
  /** Zeilen je Titel eines neuen Eintrags; 0 = nur die Zahl. */
  titleLines?: number
}

/** Gewichte sind Wurzeln der Flächenfaktoren des Prototyps (1, 0,6, 0,56, 0,5, 0,34, 0,25). */
const VARIANTS = (compact: boolean): Variant[] => [
  { weight: 1, fresh: true, titleLines: 1, topicLines: compact ? 2 : 3 },
  { weight: 0.77, fresh: true, titleLines: 1, topicLines: 2 },
  { weight: 0.75, fresh: true, titleLines: 2, topicLines: 2 },
  { weight: 0.71, fresh: true, titleLines: 0, topicLines: 1 },
  { weight: 0.58, fresh: true, titleLines: 0, topicLines: 0 },
  { weight: 0.5, fresh: true, titleLines: 0, topicLines: 0, short: true },
  { weight: 0.45, fresh: false, topicLines: 0 },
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

/** Wörter auf höchstens `maxLines` Zeilen verteilen; passt es nicht, `null` (nichts wird abgeschnitten). */
function wrapWords(
  value: string,
  measure: Measure,
  fs: number,
  width: (line: number) => number,
  maxLines: number,
): string[] | null {
  const words = value.split(/\s+/).filter(Boolean)
  const lines: string[] = []
  let at = 0
  for (let n = 0; n < maxLines && at < words.length; n++) {
    const limit = width(n)
    let line = ''
    while (at < words.length) {
      const next = line ? `${line} ${words[at]}` : words[at]
      if ((measure.body(next, true) * fs) / 100 > limit) break
      line = next
      at++
    }
    if (!line) return null
    lines.push(line)
  }
  return at < words.length ? null : lines
}

/**
 * Größter Name samt Text in einem Keil. Der Name steht links oben im freien Raum, Zeilen darunter
 * an derselben Kante. Wird es eng, fällt zuerst Text weg, nie der Name.
 */
function fitLeft(polygon: Polygon, field: FieldText, o: FitOptions): Placed | null {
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
    const wanted = o.compact ? 1 : 2
    const titles = v.fresh && v.titleLines && !v.short && field.newest?.length ? field.newest.slice(0, wanted) : []
    const freshText = v.fresh && field.fresh > 0 && !titles.length ? (v.short ? `${field.fresh}` : field.freshText(field.fresh)) : ''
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
        if (titles.length) {
          for (const item of titles) {
            const parts = wrapWords(item.title, o.measure, sizes.fresh, (n) => {
              const free = freeWidth(x, cursor + n * sizes.freshLh, sizes.freshLh, wide * 1.6, sizes.fresh * 4, ok)
              return free ? free - 2 * LABEL_PAD * sizes.fresh : 0
            }, v.titleLines ?? 1)
            if (!parts) {
              failed = true
              break
            }
            parts.forEach((text, n) =>
              lines.push({ text, kind: 'new', x, y: cursor + n * sizes.freshLh, fs: sizes.fresh, lh: sizes.freshLh, ref: item.ref }),
            )
            cursor += parts.length * sizes.freshLh + 5 * o.scale
          }
        } else if (freshText) {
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
  const small = fitLeft(polygon, bare, { ...o, fsMin: 9, fsMax: 20 * o.scale })
  if (small || o.margins.edge < 4) return small
  // Letzter Ausweg bei sehr vielen Feldern auf kleinem Bildschirm: engere Ränder, der Name bleibt.
  const tight = { edge: Math.max(2, o.margins.edge / 4), neighbour: Math.max(2, o.margins.neighbour / 4) }
  return fitLeft(polygon, bare, { ...o, margins: tight, fsMin: 7, fsMax: 20 * o.scale })
}

function flipKeepout(k: Keepout, width: number): Keepout {
  return {
    ...k,
    center: [width - k.center[0], k.center[1]],
    rect: k.rect && { ...k.rect, x: width - k.rect.x - k.rect.w },
  }
}

/** Berührt das Vieleck den rechten, nicht aber den linken Fensterrand (über mindestens 90 px)? */
export function alignsRight(polygon: Polygon, size: Size, scale: number): boolean {
  const along = (value: number) =>
    polygon.some((a, i) => {
      const b = polygon[(i + 1) % polygon.length]
      return Math.abs(a[0] - value) < 0.5 && Math.abs(b[0] - value) < 0.5 && Math.hypot(a[1] - b[1], 0) > 90 * scale
    })
  return along(size.width) && !along(0)
}

/**
 * Größter Name samt Text in einem Keil. Am Handy steht der Satz in Feldern am rechten Rand
 * rechtsbündig (wie im Prototyp): gespiegelt gerechnet, Ergebnis zurückgespiegelt.
 */
export function fitField(polygon: Polygon, field: FieldText, o: FitOptions): Placed | null {
  const right = o.align === 'right' || (o.align === undefined && o.compact && alignsRight(polygon, o.size, o.scale))
  if (!right) return fitLeft(polygon, field, o)
  const W = o.size.width
  const flip = (p: Point): Point => [W - p[0], p[1]]
  const placed = fitLeft(polygon.map(flip), field, { ...o, keepout: flipKeepout(o.keepout, W) })
  if (!placed) return null
  const width = (o.measure.name(field.name) / 100) * placed.name.fs
  return {
    ...placed,
    name: { ...placed.name, x: W - placed.name.x - width },
    lines: placed.lines.map((l) => ({ ...l, x: W - l.x, right: true })),
  }
}

/** Name in einem schmalen Keil des Fächers: so groß, wie der Keil an seiner Stelle hoch ist. */
export function fitName(polygon: Polygon, name: string, o: FitOptions): Placed | null {
  return fitField(polygon, { name, fresh: 0, freshText: () => '', topics: [] }, { ...o, fsMin: 9, fsMax: 40 * o.scale })
}

// ---------- Suchtreffer ----------

export interface HitBlock {
  title: string
  /** Auszug oder ganzer Text; Treffer stehen in `**…**`. */
  text: string
  ref: EntryRef
  /** Bester Treffer: große Überschrift und ganzer Text. */
  best?: boolean
}

export interface HitsText {
  name: string
  hits: HitBlock[]
}

interface Token {
  t: string
  hit: boolean
}

/** `**Treffer**` in Wörter mit Marke zerlegen. */
export function tokens(source: string): Token[] {
  const out: Token[] = []
  let space = false
  source.split('**').forEach((piece, i) => {
    const words = piece.split(/\s+/)
    words.forEach((word, n) => {
      if (n > 0) space = true
      if (!word) return
      out.push({ t: space && out.length ? ` ${word}` : word, hit: i % 2 === 1 })
      space = false
    })
  })
  return out
}

/** Tokens auf Zeilen verteilen; `rest` sind die nicht untergebrachten (Zeile endet dann mit „ …“). */
function wrapTokens(
  words: Token[],
  measure: Measure,
  fs: number,
  widthOf: (line: number) => number,
  maxLines: number,
): Token[][] {
  const lines: Token[][] = []
  let at = 0
  for (let n = 0; n < maxLines && at < words.length; n++) {
    const limit = widthOf(n)
    const line: Token[] = []
    while (at < words.length) {
      const joined = [...line, words[at]].map((w) => w.t).join('')
      if ((measure.body(joined, false) * fs) / 100 > limit) break
      line.push(line.length ? words[at] : { ...words[at], t: words[at].t.trimStart() })
      at++
    }
    if (!line.length) break
    lines.push(line)
  }
  if (at < words.length && lines.length) {
    const last = lines[lines.length - 1]
    const limit = widthOf(lines.length - 1)
    while (last.length > 1 && (measure.body(`${last.map((w) => w.t).join('')} …`, false) * fs) / 100 > limit) last.pop()
    last[last.length - 1] = { ...last[last.length - 1], t: `${last[last.length - 1].t.replace(/[,.;:]$/, '')} …` }
  }
  return lines
}

function fitHitsLeft(polygon: Polygon, field: HitsText, o: FitOptions): Placed | null {
  if (polygon.length < 3 || !field.hits.length) return null
  const sign = orientation(polygon)
  const wall = walls(polygon, o.size, o.margins)
  const ok = (r: Rect) => rectFits(r, wall, sign, o.keepout)
  const xs = polygon.map((p) => p[0])
  const ys = polygon.map((p) => p[1])
  const box = { left: Math.min(...xs), right: Math.max(...xs), top: Math.min(...ys), bottom: Math.max(...ys) }
  const body = (o.compact ? 15 : 18) * o.scale
  const nameWidth = o.measure.name(field.name) / 100
  const inkHeight = INK_BOTTOM - INK_TOP + (hasDescender(field.name) ? DESCENDER : 0)
  const gap = (o.compact ? 8 : 12) * o.scale
  const fsMax = o.fsMax ?? (o.compact ? 64 : 120) * o.scale
  const fsMin = o.fsMin ?? 16
  const wide = (o.compact ? 26 : 40) * body

  const place = (fs: number): Placed | null => {
    const w = nameWidth * fs
    const h = inkHeight * fs
    if (w > box.right - box.left || h > box.bottom - box.top) return null
    let best: Placed | null = null
    const rows = 14
    const cols = 5
    for (let r = 0; r <= rows; r++) {
      const y = lerp(box.top, box.bottom - h, r / rows)
      for (let c = 0; c <= cols; c++) {
        const x = lerp(box.left, box.right - w, c / cols)
        if (!ok({ x, y, w, h })) continue
        const lines: Line[] = []
        let cursor = y + h + gap
        let blocks = 0
        for (const hit of field.hits) {
          const titleFs = (hit.best ? 1.9 : 1.15) * body
          const titleLh = Math.round(titleFs * 1.25)
          const textLh = Math.round(body * 1.45)
          const start = lines.length
          const startCursor = cursor
          const titleWords = tokens(hit.title)
          const freeAt = (yy: number, hh: number, min: number) => freeWidth(x, yy, hh, wide, min, ok)
          const titleLines = wrapTokens(titleWords, o.measure, titleFs, (n) => freeAt(cursor + n * titleLh, titleLh, titleFs * 4), hit.best ? 2 : 1)
          if (!titleLines.length) break
          titleLines.forEach((l, n) =>
            lines.push({
              text: l.map((q) => q.t).join(''),
              parts: l.map((q) => ({ t: q.t, hit: q.hit })),
              kind: hit.best ? 'hit-best-title' : 'hit-title',
              x,
              y: cursor + n * titleLh,
              fs: titleFs,
              lh: titleLh,
              ref: hit.ref,
            }),
          )
          cursor += titleLines.length * titleLh
          const textLinesWanted = hit.best ? 9 : 2
          const textY = cursor
          const textLines = wrapTokens(tokens(hit.text), o.measure, body, (n) => freeAt(textY + n * textLh, textLh, body * 4), textLinesWanted)
          textLines.forEach((l, n) =>
            lines.push({
              text: l.map((q) => q.t).join(''),
              parts: l.map((q) => ({ t: q.t, hit: q.hit })),
              kind: 'hit-text',
              x,
              y: textY + n * textLh,
              fs: body,
              lh: textLh,
              ref: hit.ref,
            }),
          )
          cursor += textLines.length * textLh
          // Ein Block ohne Textzeile zählt nur, wenn es der letzte Platz war.
          if (!textLines.length && field.hits.length > 1 && blocks > 0) {
            lines.length = start
            cursor = startCursor
            break
          }
          blocks++
          cursor += gap
        }
        if (!blocks) continue
        const value = fs * (0.55 + (0.45 * blocks) / field.hits.length) + Math.min(lines.length, 12) * 3 * o.scale - (y - box.top) * 0.002 - (x - box.left) * 0.001
        if (!best || value > best.value) best = { name: { x, y: y - INK_TOP * fs, fs }, lines, value }
      }
    }
    return best
  }

  let result: Placed | null = null
  for (let fs = fsMax; fs >= fsMin; fs *= 0.86) {
    const found = place(fs)
    if (found && (!result || found.value > result.value)) result = found
  }
  return result
}

/** Name und Treffer eines Felds in der Suche; am rechten Rand rechtsbündig wie `fitField`. */
export function fitHits(polygon: Polygon, field: HitsText, o: FitOptions): Placed | null {
  const right = o.align === 'right' || (o.align === undefined && o.compact && alignsRight(polygon, o.size, o.scale))
  if (!right) return fitHitsLeft(polygon, field, o)
  const W = o.size.width
  const flip = (p: Point): Point => [W - p[0], p[1]]
  const placed = fitHitsLeft(polygon.map(flip), field, { ...o, keepout: flipKeepout(o.keepout, W) })
  if (!placed) return null
  const width = (o.measure.name(field.name) / 100) * placed.name.fs
  return { ...placed, name: { ...placed.name, x: W - placed.name.x - width }, lines: placed.lines.map((l) => ({ ...l, x: W - l.x, right: true })) }
}
