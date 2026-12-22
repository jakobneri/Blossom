// Die Felder neben den Einstellungen: zeigt Farben, Anzahl, Gewichte und Bewegung des Entwurfs sofort.
import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { UiConfig } from '../api-typen.ts'
import { shares, startFrame, wedges, type Polygon, type Size } from '../felder/engine.ts'
import { fieldTones } from '../kern/farben.ts'

const points = (polygon: Polygon) => polygon.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' ')
const centre = (polygons: Polygon[]) => {
  const all = polygons.flat()
  if (!all.length) return [0, 0] as const
  return [all.reduce((s, p) => s + p[0], 0) / all.length, all.reduce((s, p) => s + p[1], 0) / all.length] as const
}

interface Props {
  ui: UiConfig
  evening: boolean
  dark: boolean
  label: string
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
  const shapes = useMemo(() => {
    const parts = shares(
      ui.fields.map((f) => ({ weight_day: f.weight_day, weight_evening: f.weight_evening, usage: 1 })),
      evening,
      false,
    )
    const frame = startFrame(parts, size, ui.side)
    return { frame, list: wedges(frame, size) }
  }, [ui.fields, ui.side, evening, size])

  const flat = size.height < 220
  if (flat) {
    // Flache Vorschau am Handy: Streifen nebeneinander, Namen nur, wo sie ganz hineinpassen.
    const parts = shares(
      ui.fields.map((f) => ({ weight_day: f.weight_day, weight_evening: f.weight_evening, usage: 1 })),
      evening,
      true,
    )
    const dotR = Math.min(14, size.height / 5)
    const usable = size.width - dotR * 2 - 12
    const fontSize = Math.min(14, size.height / 5)
    let x = 0
    return (
      <div ref={box} className="preview-box">
      <svg className="preview" viewBox={`0 0 ${size.width} ${size.height}`} role="img" aria-label={label}>
        {ui.fields.map((f, i) => {
          const tones = fieldTones(f, ui.colors.calm)
          const width = (i === ui.fields.length - 1 ? usable - x : usable * parts[i])
          const left = x
          x += width
          const fits = width >= f.name.length * fontSize * 0.62 + 12
          return (
            <g key={f.id || i}>
              <rect x={left} y={0} width={Math.max(0, width) + 0.5} height={size.height} fill={dark ? tones.evening : tones.day} />
              {fits && (
                <text x={left + 8} y={size.height / 2} dominantBaseline="middle" fontSize={fontSize} fill={dark ? tones.text_evening : tones.text_day}>
                  {f.name}
                </text>
              )}
            </g>
          )
        })}
        <rect x={usable} y={0} width={size.width - usable} height={size.height} fill="var(--settings)" />
        <circle cx={size.width - dotR - 6} cy={size.height / 2} r={dotR} fill="var(--dot)" stroke="var(--settings-ink)" strokeWidth={1} />
      </svg>
      </div>
    )
  }
  return (
    <div ref={box} className="preview-box">
    <svg className="preview" viewBox={`0 0 ${size.width} ${size.height}`} role="img" aria-label={label}>
      {ui.fields.map((f, i) => {
        const tones = fieldTones(f, ui.colors.calm)
        const [x, y] = centre(shapes.list[i] ?? [])
        const fill = dark ? tones.evening : tones.day
        return (
          <g key={f.id || i} className="preview-field" style={{ transition: 'var(--motion-search-morph)' }}>
            {(shapes.list[i] ?? []).map((poly, k) => (
              <polygon key={k} points={points(poly)} fill={fill} />
            ))}
            <text x={x} y={y} fontSize={Math.min(46, size.width / 10)} textAnchor="middle" dominantBaseline="middle" fill={dark ? tones.text_evening : tones.text_day}>
              {f.name}
            </text>
          </g>
        )
      })}
      <circle cx={shapes.frame.dot[0]} cy={shapes.frame.dot[1]} r={shapes.frame.radius} fill="var(--dot)" />
    </svg>
    </div>
  )
}
