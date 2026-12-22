// Eine Szene: Lage der Felder, des Punkts und aller Namen und Zeilen für einen Zustand der Bühne.
import type { Field, FieldSearch, UiConfig } from '../api-typen.ts'
import { area, cutouts, openFrame, startFrame, wedges, type Frame, type Polygon, type Size } from './engine.ts'
import { flowMargins, type Row } from './fluss.ts'
import { fitField, fitHits, fitName, type Line, type Measure } from './satz.ts'
import { hitBlocks, searchLayout, type Bar, type BarSize } from './suche.ts'
import { fitTargets, type TargetView } from './ziele.ts'

export type Mode = { kind: 'start' } | { kind: 'open'; index: number } | { kind: 'search' } | { kind: 'pick' }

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
  lines: Line[][]
  rows: Row[][]
}

/** Was die Leiste gerade zeigt. */
export interface Typing {
  bar: BarSize
  weights: number[]
  lead: number
  results: FieldSearch | null
  /** Themen als Ziele; `null`, solange gesucht wird. */
  targets: TargetView | null
  /** Am Handy: ein Feld groß, die anderen als Fächer. */
  fan: boolean
}

export interface SceneInput {
  fields: Field[]
  size: Size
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
}

export const biggest = (parts: Polygon[]): Polygon | null =>
  parts.reduce<Polygon | null>((a, b) => (!a || area(b) > area(a) ? b : a), null)

export const circle = (frame: Frame): Bar => ({ x: frame.dot[0], y: frame.dot[1], w: frame.radius * 2, h: frame.radius * 2, r: frame.radius })

export function buildScene(mode: Mode, input: SceneInput): Scene {
  const { fields, size, measure, compact, scale, typing } = input
  const layout =
    mode.kind === 'search' || mode.kind === 'pick'
      ? searchLayout(typing.weights, typing.lead, typing.fan, typing.bar, size, compact, scale)
      : null
  const frame = layout?.frame ?? (mode.kind === 'open' ? openFrame(mode.index, fields.length, size) : startFrame(input.parts, size, input.side))
  const box = layout?.bar ?? circle(frame)
  const air = (compact ? 12 : 34) * scale
  const barRect = layout && {
    x: box.x - box.w / 2 - air,
    y: box.y - box.h / 2 - air,
    w: box.w + 2 * air,
    h: box.h + 2 * air + (compact ? size.height : 0),
  }
  const common = {
    size,
    measure,
    compact,
    scale,
    keepout: {
      center: frame.dot,
      radius: mode.kind === 'open' || layout ? 0 : frame.radius + (compact ? 8 : 18) * scale,
      rect: barRect ?? undefined,
    },
    margins: mode.kind === 'open' ? { edge: 8 * scale, neighbour: 8 * scale } : { edge: compact ? 18 : 40, neighbour: compact ? 15 : 30 },
  }
  const polygons = wedges(frame, size).map(biggest)
  const names: Box[] = []
  const lines: Line[][] = []
  const rows: Row[][] = []
  const put = (placed: { name: { x: number; y: number; fs: number }; lines?: Line[]; rows?: Row[] } | null) => {
    names.push(placed ? { ...placed.name, o: 1 } : { x: 0, y: 0, fs: 10, o: 0 })
    lines.push(placed?.lines ?? [])
    rows.push(placed?.rows ?? [])
  }
  const middle = (p: Polygon) => p.reduce((s, q) => s + q[0], 0) / p.length

  fields.forEach((f, i) => {
    const polygon = polygons[i]
    if (!polygon) return put(null)
    if (mode.kind === 'open' || (typing.fan && layout && i !== typing.lead)) {
      if (mode.kind === 'open' && i === mode.index) return put(null)
      return put(fitName(polygon, f.name, { ...common, margins: { edge: 8 * scale, neighbour: 8 * scale }, align: middle(polygon) > size.width / 2 ? 'right' : 'left' }))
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
      const blocks = hitBlocks(typing.results, f.id)
      return put(blocks.length ? fitHits(polygon, { name: f.name, hits: blocks }, common) : fitName(polygon, f.name, { ...common, fsMax: (compact ? 26 : 40) * scale }))
    }
    put(
      fitField(
        polygon,
        {
          name: f.name,
          fresh: f.new_entries,
          freshText: input.freshText,
          newest: f.newest.map((n) => ({ title: n.title, ref: { kind: n.kind, id: n.id } })),
          topics: f.topics.map((t) => t.name),
        },
        common,
      ),
    )
  })
  return { frame, box, names, lines, rows }
}
