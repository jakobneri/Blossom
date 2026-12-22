// Die Felder neben den Einstellungen: Keile um den Punkt mit den Farben, der Anzahl und den Gewichten des Entwurfs.
// Die Namen setzt `fitName` aus dem Satz der Felder; wo ein Name nicht hineinpasst, fehlt er.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { UiConfig } from '../api-typen.ts'
import { area, isCompact, scaleOf, shares, startFrame, wedges, type Polygon, type Size } from '../felder/engine.ts'
import { fitName, type Measure } from '../felder/satz.ts'
import { fieldTones } from '../kern/farben.ts'
import { HEADING_FONTS } from '../kern/schriften.ts'

interface Props {
  ui: UiConfig
  evening: boolean
  dark: boolean
  label: string
}

const biggest = (parts: Polygon[]): Polygon | null =>
  parts.reduce<Polygon | null>((a, b) => (!a || area(b) > area(a) ? b : a), null)

const path = (polygons: Polygon[]) =>
  polygons.map((p) => `M${p.map((q) => `${q[0].toFixed(1)} ${q[1].toFixed(1)}`).join('L')}Z`).join('')

/** Breite der Namen in der Überschriftschrift, per Canvas gemessen (Laufweite eingerechnet). */
function useMeasure(family: string, spacing: number, ready: boolean): Measure {
  return useMemo(() => {
    const ctx = document.createElement('canvas').getContext('2d')
    const cache = new Map<string, number>()
    const name = (value: string) => {
      let width = cache.get(value)
      if (width === undefined) {
        if (ctx) {
          ctx.font = `700 100px ${family}`
          ;(ctx as CanvasRenderingContext2D & { letterSpacing: string }).letterSpacing = `${spacing * 100}px`
          width = ctx.measureText(value).width
        } else width = value.length * 55
        cache.set(value, width)
      }
      return width
    }
    return { name, body: (value: string) => name(value) * 0.8 }
    // `ready` erneuert die Messung, sobald die Schrift geladen ist.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [family, spacing, ready])
}

export default function Vorschau({ ui, evening, dark, label }: Props) {
  const box = useRef<HTMLDivElement>(null)
  const [size, setSize] = useState<Size>({ width: 520, height: 800 })
  useLayoutEffect(() => {
    const el = box.current
    if (!el) return
    const measure = () => setSize({ width: Math.max(160, el.clientWidth), height: Math.max(120, el.clientHeight) })
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  const heading = HEADING_FONTS[ui.fonts.heading] ?? HEADING_FONTS.heros
  const [ready, setReady] = useState(false)
  useEffect(() => {
    let active = true
    setReady(false)
    document.fonts.load(`700 20px ${heading.family}`, 'Aa').then(
      () => active && setReady(true),
      () => active && setReady(true),
    )
    return () => {
      active = false
    }
  }, [heading.family])
  const measure = useMeasure(heading.family, heading.spacing, ready)

  const scene = useMemo(() => {
    const compact = isCompact(size)
    const scale = scaleOf(size)
    const parts = shares(
      ui.fields.map((f) => ({ weight_day: f.weight_day, weight_evening: f.weight_evening, usage: 1 })),
      evening,
      compact,
    )
    const frame = startFrame(parts, size, ui.side)
    const polygons = wedges(frame, size)
    const names = polygons.map((poly, i) => {
      const big = biggest(poly)
      if (!big) return null
      return fitName(big, ui.fields[i].name, {
        size,
        measure,
        compact,
        scale,
        keepout: { center: frame.dot, radius: frame.radius + (compact ? 6 : 14) * scale },
        margins: { edge: 6, neighbour: 6 },
        fsMax: 30,
      })
    })
    return { frame, polygons, names }
  }, [ui.fields, ui.side, evening, size, measure])

  return (
    <div ref={box} className="preview-box">
      <svg className="preview" viewBox={`0 0 ${size.width} ${size.height}`} role="img" aria-label={label}>
        {ui.fields.map((f, i) => {
          const tones = fieldTones(f, ui.colors.calm)
          const placed = scene.names[i]
          return (
            <g key={f.id || i} className="preview-field">
              <path d={path(scene.polygons[i] ?? [])} fill={dark ? tones.evening : tones.day} />
              {placed && (
                <text
                  x={placed.name.x}
                  y={placed.name.y + placed.name.fs * 0.85}
                  fontSize={placed.name.fs}
                  fill={dark ? tones.text_evening : tones.text_day}
                >
                  {f.name}
                </text>
              )}
            </g>
          )
        })}
        <circle cx={scene.frame.dot[0]} cy={scene.frame.dot[1]} r={scene.frame.radius} fill="var(--dot)" />
      </svg>
    </div>
  )
}
