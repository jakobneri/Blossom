// Feld-Engine: Alle Felder treffen sich im Punkt, jedes ist der Keil zwischen zwei Strahlen.
// Reine Funktionen ohne DOM.
import type { Curve, UiConfig } from '../api-typen.ts'

export type Point = readonly [x: number, y: number]
/** Konvexes Vieleck, Ecken im Uhrzeigersinn auf dem Bildschirm. */
export type Polygon = Point[]

export interface Size {
  width: number
  height: number
}

/** Lage aller Felder: Feld i liegt zwischen `bounds[i]` und `bounds[i + 1]` (Bogenmaß, y nach unten). */
export interface Frame {
  dot: Point
  radius: number
  /** Eine Grenze mehr als Felder, aufsteigend, über genau eine Umdrehung. */
  bounds: number[]
}

export interface Weighted {
  weight_day: number
  weight_evening: number
  usage: number
}

const TAU = Math.PI * 2
const RAYS = 1440
/** Bis zu dieser Breite gilt die Anordnung fürs Handy. */
export const COMPACT_WIDTH = 900
/** Ab diesem Anteil an der Fläche öffnet Loslassen des Punkts das Feld. */
export const OPEN_SHARE = 0.42

const lerp = (a: number, b: number, t: number) => a + (b - a) * t
const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v))
const sum = (list: number[]) => list.reduce((a, b) => a + b, 0)

export const isCompact = (size: Size) => size.width <= COMPACT_WIDTH

/** Maßstab für alle Längen; 1 bei einem üblichen Fenster. */
export function scaleOf({ width, height }: Size): number {
  return width <= COMPACT_WIDTH
    ? clamp(Math.min(width / 390, height / 760), 0.94, 1.5)
    : clamp(Math.min(width / 1440, height / 900), 0.86, 1.7)
}

// ---------- Gewichte ----------

/**
 * Anteil jedes Felds an der Fläche, zusammen 1. Kein Feld unter 5 %, am Handy 8,5 %. Reicht der
 * Platz dafür nicht, sinkt das Minimum auf drei Viertel des Durchschnitts.
 */
export function shares(fields: Weighted[], evening: boolean, compact: boolean): number[] {
  const raw = fields.map((f) => Math.max(0, (evening ? f.weight_evening : f.weight_day) * f.usage))
  // Am Handy liegen die Größen näher beieinander, sonst bleibt für kleine Felder kein Name.
  const weights = compact ? raw.map((w) => w ** 0.72) : raw
  const wanted = compact ? 0.085 : 0.05
  return atLeast(weights, wanted * fields.length > 1 ? 0.75 / fields.length : wanted)
}

function atLeast(weights: number[], min: number): number[] {
  const total = sum(weights)
  if (total <= 0) return weights.map(() => 1 / weights.length)
  const fixed = new Set<number>()
  for (;;) {
    const rest = 1 - fixed.size * min
    const free = sum(weights.filter((_, i) => !fixed.has(i)))
    const out = weights.map((w, i) => (fixed.has(i) ? min : (w / free) * rest))
    const small = out.findIndex((v, i) => !fixed.has(i) && v < min)
    if (small < 0) return out
    fixed.add(small)
  }
}

/** Das Feld unter dem Zeiger wächst um `amount` %. */
export function grown(list: number[], index: number, amount: number): number[] {
  const out = list.map((v, i) => (i === index ? v * (1 + amount / 100) : v))
  const total = sum(out)
  return out.map((v) => v / total)
}

// ---------- Geometrie ----------

/** Strecke eines Strahls im Fenster als Abstände vom Punkt. */
function ray(dot: Point, angle: number, size: Size): [number, number] | null {
  let near = 0
  let far = Infinity
  const axes = [
    [dot[0], Math.cos(angle), size.width],
    [dot[1], Math.sin(angle), size.height],
  ]
  for (const [p, d, max] of axes) {
    if (Math.abs(d) < 1e-9) {
      if (p < 0 || p > max) return null
      continue
    }
    const u = -p / d
    const v = (max - p) / d
    near = Math.max(near, Math.min(u, v))
    far = Math.min(far, Math.max(u, v))
  }
  return far > near ? [near, far] : null
}

/** Grenzwinkel ab `seam`, sodass die Flächen den Anteilen entsprechen. */
export function splitByArea(dot: Point, size: Size, seam: number, parts: number[], span = TAU): number[] {
  const step = span / RAYS
  const covered = new Float64Array(RAYS + 1)
  for (let i = 0; i < RAYS; i++) {
    const hit = ray(dot, seam + step * (i + 0.5), size)
    covered[i + 1] = covered[i] + (hit ? ((hit[1] ** 2 - hit[0] ** 2) * step) / 2 : 0)
  }
  const perPart = covered[RAYS] / sum(parts)
  const bounds = [seam]
  let target = 0
  let i = 0
  for (const part of parts.slice(0, -1)) {
    target += part * perPart
    while (i < RAYS - 1 && covered[i + 1] < target) i++
    bounds.push(seam + step * (i + (target - covered[i]) / Math.max(1e-9, covered[i + 1] - covered[i])))
  }
  bounds.push(seam + span)
  return bounds
}

function cut(polygon: Polygon, dot: Point, nx: number, ny: number): Polygon {
  const out: Polygon = []
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length]
    const da = (a[0] - dot[0]) * nx + (a[1] - dot[1]) * ny
    const db = (b[0] - dot[0]) * nx + (b[1] - dot[1]) * ny
    if (da >= 0) out.push(a)
    if (da >= 0 !== db >= 0) {
      const t = da / (da - db)
      out.push([lerp(a[0], b[0], t), lerp(a[1], b[1], t)])
    }
  })
  return out
}

/** Keil zwischen zwei Winkeln, im Fenster beschnitten. Über 180° sind es zwei konvexe Teile. */
export function wedge(dot: Point, size: Size, from: number, to: number): Polygon[] {
  if (to - from < 1e-4) return []
  const { width, height } = size
  const window: Polygon = [
    [0, 0],
    [width, 0],
    [width, height],
    [0, height],
  ]
  const between = (a: number, b: number) =>
    cut(cut(window, dot, -Math.sin(a), Math.cos(a)), dot, Math.sin(b), -Math.cos(b))
  const middle = (from + to) / 2
  const parts = to - from <= Math.PI ? [between(from, to)] : [between(from, middle), between(middle, to)]
  return parts.filter((p) => p.length > 2)
}

/** Alle brauchbaren konvexen Ausschnitte eines Keils: Über 180° passt Text je nach Richtung in mehrere. */
export function cutouts(dot: Point, size: Size, from: number, to: number): Polygon[] {
  if (to - from <= Math.PI) return wedge(dot, size, from, to)
  const quarter = Math.PI / 2
  const starts = [from, to - Math.PI]
  for (let q = Math.ceil(from / quarter); q * quarter <= to - Math.PI + 1e-6; q++) starts.push(q * quarter)
  return starts.flatMap((a) => wedge(dot, size, a, a + Math.PI))
}

/** Vielecke je Feld. */
export function wedges(frame: Frame, size: Size): Polygon[][] {
  return frame.bounds.slice(0, -1).map((from, i) => wedge(frame.dot, size, from, frame.bounds[i + 1]))
}

export function area(polygon: Polygon): number {
  let twice = 0
  polygon.forEach((a, i) => {
    const b = polygon[(i + 1) % polygon.length]
    twice += a[0] * b[1] - b[0] * a[1]
  })
  return Math.abs(twice) / 2
}

/** Tatsächlicher Anteil jedes Felds am Fenster. */
export function areaShares(frame: Frame, size: Size): number[] {
  return wedges(frame, size).map((parts) => sum(parts.map(area)) / (size.width * size.height))
}

/** Feld an einer Stelle des Fensters. */
export function fieldAt(frame: Frame, [x, y]: Point): number {
  const start = frame.bounds[0]
  const angle = start + ((((Math.atan2(y - frame.dot[1], x - frame.dot[0]) - start) % TAU) + TAU) % TAU)
  const next = frame.bounds.findIndex((b) => b > angle)
  return next < 1 ? frame.bounds.length - 2 : next - 1
}

// ---------- Anordnungen ----------

/** Dreht Grenzen, die mit Feld `first` beginnen, zurück auf die Reihenfolge der Felder. */
export function rotate(bounds: number[], first: number): number[] {
  const n = bounds.length - 1
  const out: number[] = []
  for (let j = 0; j < n; j++) {
    const i = (first + j) % n
    out[i] = i < first ? bounds[j] - TAU : bounds[j]
  }
  out.push(out[0] + TAU)
  return out
}

/** Startseite: am Rechner Punkt in der Mitte, am Handy unter dem Daumen. */
export function startFrame(parts: number[], size: Size, side: UiConfig['side']): Frame {
  const { width, height } = size
  const scale = scaleOf(size)
  if (!isCompact(size)) {
    const dot: Point = [width * 0.515, height * 0.54]
    return { dot, radius: 46 * scale, bounds: splitByArea(dot, size, -1.62, parts) }
  }
  const radius = 38 * scale
  if (side === 'right') {
    const dot: Point = [width - 50 * scale, height * 0.535]
    return { dot, radius, bounds: splitByArea(dot, size, 0, parts) }
  }
  // Links beginnt das größte Feld oben, sonst stünden seine Zeilen unter der Hand.
  const dot: Point = [50 * scale, height * 0.535]
  const first = parts.indexOf(Math.max(...parts))
  const ordered = parts.map((_, j) => parts[(first + j) % parts.length])
  return { dot, radius, bounds: rotate(splitByArea(dot, size, Math.PI, ordered), first) }
}

const FAN = { wide: [0, 96, 132, 168, 200, 228, 250], compact: [0, 90, 126, 156, 184, 212, 230] }

/** Höhe des Fächers über dem unteren Rand, wenn `count - 1` Felder darin liegen. */
export function fanHeight(count: number, compact: boolean, scale: number): number {
  return (compact ? FAN.compact : FAN.wide)[Math.ceil((count - 1) / 2)] * scale
}

/** Grenzen für ein großes Feld `open` und die anderen als Fächer darunter, gleichmäßig nach rechts und links verteilt. */
export function fanBounds(dot: Point, open: number, count: number, width: number, floor: number, fan: number): number[] {
  const right = Math.ceil((count - 1) / 2)
  const left = count - 1 - right
  const angle = (x: number, y: number) => Math.atan2(y - dot[1], x - dot[0])
  const positive = (a: number) => (a < 0 ? a + TAU : a)
  const bounds = [count > 1 ? positive(angle(0, floor - fan)) : Math.PI]
  for (let j = 1; j < count; j++) {
    if (j <= right) bounds.push(angle(width, floor - (fan * (right - j + 1)) / right) + TAU)
    else if (j === right + 1) bounds.push(TAU * 1.25)
    else bounds.push(positive(angle(0, floor - (fan * (j - right - 1)) / left)) + TAU)
  }
  bounds.push(bounds[0] + TAU)
  return rotate(bounds, open)
}

/** Ein Feld offen, die anderen als Fächer am unteren Rand. */
export function openFrame(open: number, count: number, size: Size): Frame {
  const { width, height } = size
  const compact = isCompact(size)
  const scale = scaleOf(size)
  const fan = Math.min(fanHeight(count, compact, scale), height * 0.45)
  const dot: Point = [width / 2, height - (compact ? 58 : 54) * scale]
  return { dot, radius: (compact ? 31 : 34) * scale, bounds: fanBounds(dot, open, count, width, height, fan) }
}

/**
 * Eine Seite ohne Feld (nicht zugeordnet, Code): Alle Felder liegen im Fächer, darüber bleibt die Fläche
 * zwischen der letzten und der ersten Grenze frei.
 */
export function pageFrame(count: number, size: Size): Frame {
  const frame = openFrame(count, count + 1, size)
  return { ...frame, bounds: frame.bounds.slice(0, count + 1) }
}

// ---------- Bewegung ----------

function keepInside(dot: Point, radius: number, size: Size): Point {
  const inside = (v: number, max: number) => (max < 2 * radius ? max / 2 : clamp(v, radius, max - radius))
  return [inside(dot[0], size.width), inside(dot[1], size.height)]
}

/** Punkt wird gezogen: Die Winkel bleiben, der Punkt bleibt im Fenster. */
export function dragFrame(frame: Frame, dot: Point, size: Size): Frame {
  return { ...frame, dot: keepInside(dot, frame.radius, size) }
}

/** Dieselbe Lage, aber höchstens eine halbe Umdrehung von `from` entfernt, damit sich nichts im Kreis dreht. */
export function nearest(from: Frame, to: Frame): Frame {
  const offset = sum(to.bounds.map((b, i) => b - from.bounds[i])) / to.bounds.length
  const turns = Math.round(offset / TAU) * TAU
  return turns === 0 ? to : { ...to, bounds: to.bounds.map((b) => b - turns) }
}

/**
 * Zwischenbild bei Fortschritt `t`. Schwingt die Kurve über (`t` unter 0 oder über 1), wird kein Feld
 * schmaler als null, die übrigen teilen sich den Rest, und der Punkt bleibt im Fenster.
 */
export function interpolate(from: Frame, to: Frame, t: number, size: Size): Frame {
  if (t === 0) return from
  if (t === 1) return to
  const width = (f: Frame, i: number) => f.bounds[i + 1] - f.bounds[i]
  const widths = from.bounds.slice(0, -1).map((_, i) => Math.max(0, lerp(width(from, i), width(to, i), t)))
  const stretch = TAU / sum(widths)
  const bounds = [lerp(from.bounds[0], to.bounds[0], t)]
  for (const w of widths) bounds.push(bounds[bounds.length - 1] + w * stretch)
  const radius = Math.max(0, lerp(from.radius, to.radius, t))
  const dot: Point = [lerp(from.dot[0], to.dot[0], t), lerp(from.dot[1], to.dot[1], t)]
  return { dot: keepInside(dot, radius, size), radius, bounds }
}

/** Wert einer Kurve wie bei `cubic-bezier` in CSS; `time` von 0 bis 1. */
export function ease([x1, y1, x2, y2]: Curve, time: number): number {
  if (time <= 0) return 0
  if (time >= 1) return 1
  const bezier = (a: number, b: number, s: number) => 3 * a * s * (1 - s) ** 2 + 3 * b * s ** 2 * (1 - s) + s ** 3
  // x wächst über s nie rückwärts, Halbieren trifft also immer.
  let low = 0
  let high = 1
  for (let i = 0; i < 40; i++) {
    const middle = (low + high) / 2
    if (bezier(x1, x2, middle) < time) low = middle
    else high = middle
  }
  return bezier(y1, y2, (low + high) / 2)
}

/** Anteil der Dauer, ab dem die Felder zu 93 % am Ziel sind und es bleiben. Erst dann erscheint Text. */
export function settledAt(curve: Curve): number {
  const steps = 200
  for (let i = steps; i > 0; i--) if (Math.abs(1 - ease(curve, (i - 1) / steps)) > 0.07) return i / steps
  return 0
}
