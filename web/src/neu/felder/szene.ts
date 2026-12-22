// Eine Szene: Lage der Felder, des Punkts und aller Namen und Zeilen für einen Zustand der Bühne.
import type { Field, FieldSearch, UiConfig } from '../api-typen.ts'
import { area, cutouts, openFrame, pageFrame, startFrame, wedges, type Frame, type Polygon, type Size } from './engine.ts'
import { flowMargins, type Block, type Obstacle, type Row } from './fluss.ts'
import { fitStart } from './anfang.ts'
import { fitFanName, pageHeading } from './faecher.ts'
import { type Measure, type Rect } from './satz.ts'
import { searchLayout, type Bar, type BarSize } from './suche.ts'
import { fitHits, hitsOf } from './treffer.ts'
import type { Route } from '../eintrag/route.ts'
import { fitTargets, type TargetView } from './ziele.ts'

export type Mode = { kind: 'start' } | { kind: 'open'; index: number } | { kind: 'search' } | { kind: 'pick' } | { kind: 'page' }

export interface Box {
  x: number
  y: number
  fs: number
  o: number
}

export interface Scene {
  frame: Frame
  /** Der Punkt als Kasten: ein Kreis, beim Tippen die Leiste. */
  box: Bar
  names: Box[]
  rows: Row[][]
}

/** Eine Zeile unter dem Getippten: Treffer, die in keinem Feld liegen. */
export interface TypingGroup {
  label: string
  code: boolean
  items: { label: string; route: Route }[]
  more: { label: string; route: Route } | null
}

/** Was die Leiste gerade zeigt. */
export interface Typing {
  bar: BarSize
  weights: number[]
  lead: number
  results: FieldSearch | null
  /** Themen als Ziele; `null`, solange gesucht wird. */
  targets: TargetView | null
  /** Treffer unter dem Text in der Leiste. */
  groups: TypingGroup[]
  /** Am Handy: ein Feld groß, die anderen als Fächer. */
  fan: boolean
}

export interface SceneInput {
  fields: Field[]
  size: Size
  /** Höhe über der Bildschirmtastatur; dort endet die Suche. */
  visible: number
  measure: Measure
  compact: boolean
  scale: number
  /** Maßstab für Text: `scale` mal `ui.fonts.size`. */
  textScale: number
  /** Anteile der Felder auf der Startseite. */
  parts: number[]
  side: UiConfig['side']
  typing: Typing
  freshText: (count: number) => string
  /** Hinweis am Punkt; leer = keiner. */
  hint: string
  /** Die offene Seite beginnt mit dem Namen des Felds; er wandert dorthin. */
  heading: boolean
}

/** Platz des Hinweises am Punkt; Text läuft daran vorbei. Maße wie `.hinweis` in felder.css. */
export function hintBox(frame: Frame, { hint, size, measure, textScale, scale }: Pick<SceneInput, 'hint' | 'size' | 'measure' | 'textScale' | 'scale'>): Rect | undefined {
  if (!hint) return undefined
  const w = (measure.body(hint, true) * 18 * textScale) / scale / 100 + 36
  const h = 44
  const gap = 10
  const under = frame.dot[1] + frame.radius + gap
  const y = under + h < size.height ? under : frame.dot[1] - frame.radius - gap - h
  return { x: Math.min(Math.max(8, frame.dot[0] - w / 2), size.width - w - 8), y: Math.max(8, y), w, h }
}

const TAU = Math.PI * 2

export const biggest = (parts: Polygon[]): Polygon | null =>
  parts.reduce<Polygon | null>((a, b) => (!a || area(b) > area(a) ? b : a), null)

export const circle = (frame: Frame): Bar => ({ x: frame.dot[0], y: frame.dot[1], w: frame.radius * 2, h: frame.radius * 2, r: frame.radius })

function startObstacles(frame: Frame, input: SceneInput): Obstacle[] {
  const hint = hintBox(frame, input)
  const air = 6 * input.scale
  return [
    { x: frame.dot[0], y: frame.dot[1], r: frame.radius + (input.compact ? 8 : 18) * input.scale },
    ...(hint ? [{ x: hint.x - air, y: hint.y - air, w: hint.w + 2 * air, h: hint.h + 2 * air }] : []),
  ]
}

function startBlock(polygon: Polygon, f: Field, { size, measure, compact, scale, textScale, freshText }: SceneInput, obstacles: Obstacle[], rough: boolean, floor?: number): Block | null {
  const text = {
    name: f.name,
    fresh: f.new_entries,
    freshText,
    newest: f.newest.map((n) => ({ title: n.title, ref: { kind: n.kind, id: n.id } })),
    topics: f.topics,
  }
  return fitStart(polygon, text, { size, measure, compact, scale, textScale, obstacles, rough, floor, ...(floor === undefined ? {} : { fsMin: (compact ? 22 : 40) * scale, fsMax: (compact ? 90 : 260) * scale, gap: (compact ? 9 : 14) * scale }) })
}

const HIDDEN: Box = { x: 0, y: 0, fs: 10, o: 0 }

/** Startseite für eine beliebige Lage des Punkts, solange er gezogen wird. */
export function dragScene(frame: Frame, input: SceneInput, rough: boolean): Scene {
  const obstacles = startObstacles(frame, { ...input, hint: '' })
  const blocks = wedges(frame, input.size).map((parts, i) => {
    const polygon = biggest(parts)
    return polygon && startBlock(polygon, input.fields[i], input, obstacles, rough)
  })
  return { frame, box: circle(frame), names: blocks.map((b) => (b ? { ...b.name, o: 1 } : HIDDEN)), rows: blocks.map((b) => b?.rows ?? []) }
}

export function buildScene(mode: Mode, input: SceneInput): Scene {
  const { fields, size, measure, compact, scale, typing } = input
  const layout =
    mode.kind === 'search' || mode.kind === 'pick'
      ? searchLayout(typing.weights, typing.lead, typing.fan, typing.bar, { width: size.width, height: input.visible }, compact, scale)
      : null
  const frame = layout?.frame ?? (mode.kind === 'open' ? openFrame(mode.index, fields.length, size) : mode.kind === 'page' ? pageFrame(fields.length, size) : startFrame(input.parts, size, input.side))
  const box = layout?.bar ?? circle(frame)
  const air = (compact ? 12 : 34) * scale
  const paged = mode.kind === 'open' || mode.kind === 'page'
  const barRect = layout && {
    x: box.x - box.w / 2 - air,
    y: box.y - box.h / 2 - air,
    w: box.w + 2 * air,
    h: box.h + 2 * air + (compact ? size.height : 0),
  }
  const polygons = wedges(frame, size).map(biggest)
  const names: Box[] = []
  const rows: Row[][] = []
  const put = (placed: { name: { x: number; y: number; fs: number }; rows?: Row[] } | null) => {
    names.push(placed ? { ...placed.name, o: 1 } : HIDDEN)
    rows.push(placed?.rows ?? [])
  }

  fields.forEach((f, i) => {
    const polygon = polygons[i]
    if (!polygon) return put(null)
    if (paged || (typing.fan && layout && i !== typing.lead)) {
      if (mode.kind === 'open' && i === mode.index) return put(input.heading ? pageHeading(f.name, false, size.width, input) : null)
      return put(fitFanName(polygon, f.name, { width: size.width, floor: layout?.floor ?? size.height, measure, compact, scale, textScale: input.textScale }))
    }
    if (layout && typing.targets) {
      return put(
        fitTargets(cutouts(frame.dot, size, frame.bounds[i], frame.bounds[i + 1]), f.name, typing.targets.words[i], i === typing.lead, typing.fan, {
          size,
          measure,
          compact,
          scale,
          textScale: input.textScale,
          obstacles: [barRect!],
          margins: flowMargins(compact, scale),
          floor: layout.floor,
        }),
      )
    }
    if (layout && typing.results) {
      const from = ((frame.bounds[i] % TAU) + TAU) % TAU
      const spans = from < 1e-3 || from + frame.bounds[i + 1] - frame.bounds[i] >= TAU + Math.PI
      const { width, height } = size
      const deep: Polygon | null = !compact && spans ? [[0, frame.dot[1]], [width, frame.dot[1]], [width, height], [0, height]] : null
      return put(
        fitHits(cutouts(frame.dot, size, frame.bounds[i], frame.bounds[i + 1]), deep, f.name, hitsOf(typing.results, f.id), i === typing.lead, {
          size,
          measure,
          compact,
          scale,
          textScale: input.textScale,
          obstacles: [barRect!],
          bar: barRect!,
          margins: flowMargins(compact, scale),
          floor: layout.floor,
        }),
      )
    }
    put(startBlock(polygon, f, input, layout ? [barRect!] : startObstacles(frame, input), false, layout?.floor))
  })
  return { frame, box, names, rows }
}
