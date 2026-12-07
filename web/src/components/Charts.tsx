// Schlichte SVG-Diagramme ohne Bibliothek: Säulen (auch gestapelt) und Linie,
// mit Hover-Tooltip und Tabellenansicht. Farben siehe index.css (--series-*).
import { useEffect, useId, useRef, useState } from 'react'

export interface Series {
  key: string
  label: string
  color: string
}

export interface Point {
  label: string
  values: Partial<Record<string, number>>
}

const H = 170

/** Breite des Containers in Pixeln, damit Schrift und Striche nicht mitskalieren. */
function useWidth() {
  const ref = useRef<HTMLDivElement>(null)
  const [w, setW] = useState(640)
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const ro = new ResizeObserver(([e]) => setW(Math.max(200, Math.round(e.contentRect.width))))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])
  return [ref, w] as const
}
const PAD = { top: 10, right: 8, bottom: 22, left: 40 }

function niceMax(v: number) {
  if (v <= 0) return 1
  const p = 10 ** Math.floor(Math.log10(v))
  const m = v / p
  return (m <= 1 ? 1 : m <= 2 ? 2 : m <= 5 ? 5 : 10) * p
}

const fmt = (v: number) => (Number.isInteger(v) ? v.toLocaleString('de-DE') : v.toLocaleString('de-DE', { maximumFractionDigits: 1 }))

function Frame({
  W,
  max,
  unit,
  children,
  labels,
  title,
}: {
  W: number
  max: number
  unit?: string
  children: React.ReactNode
  labels: string[]
  title: string
}) {
  const ih = H - PAD.top - PAD.bottom
  const ticks = [0, max / 2, max]
  const step = Math.max(1, Math.ceil(labels.length / Math.max(2, Math.floor(W / 70))))
  const bw = (W - PAD.left - PAD.right) / Math.max(1, labels.length)
  return (
    <svg viewBox={`0 0 ${W} ${H}`} width={W} height={H} className="chart" role="img" aria-label={title}>
      {ticks.map((t) => {
        const y = PAD.top + ih - (t / max) * ih
        return (
          <g key={t}>
            <line x1={PAD.left} x2={W - PAD.right} y1={y} y2={y} className="grid" />
            <text x={PAD.left - 6} y={y + 3} className="axis" textAnchor="end">
              {fmt(t)}
              {unit && t > 0 ? unit : ''}
            </text>
          </g>
        )
      })}
      {labels.map((l, i) =>
        i % step === 0 ? (
          <text key={i} x={PAD.left + bw * i + bw / 2} y={H - 6} className="axis" textAnchor="middle">
            {l}
          </text>
        ) : null,
      )}
      {children}
    </svg>
  )
}

/** Säulen; mehrere Serien werden gestapelt. */
export function Columns({ title, series, data, unit }: { title: string; series: Series[]; data: Point[]; unit?: string }) {
  const [hover, setHover] = useState<number | null>(null)
  const [ref, W] = useWidth()
  const id = useId()
  const totals = data.map((d) => series.reduce((s, x) => s + (d.values[x.key] ?? 0), 0))
  const max = niceMax(Math.max(0, ...totals))
  const ih = H - PAD.top - PAD.bottom
  const bw = (W - PAD.left - PAD.right) / Math.max(1, data.length)
  const barW = Math.max(2, Math.min(28, bw * 0.7))
  return (
    <figure className="chart-box" aria-describedby={id}>
      <figcaption>
        {title}
        {series.length > 1 && <Legend series={series} />}
      </figcaption>
      <div className="chart-wrap" ref={ref} onMouseLeave={() => setHover(null)}>
        <Frame W={W} max={max} unit={unit} labels={data.map((d) => d.label)} title={title}>
          {data.map((d, i) => {
            let y0 = PAD.top + ih
            const x = PAD.left + bw * i + (bw - barW) / 2
            const parts = series.map((s, si) => {
              const v = d.values[s.key] ?? 0
              const h = (v / max) * ih
              // 2px Abstand zwischen gestapelten Segmenten.
              const gap = si > 0 && h > 0 ? 2 : 0
              const y = y0 - h
              y0 = y - gap
              const top = si === series.length - 1 || series.slice(si + 1).every((n) => !(d.values[n.key] ?? 0))
              return v > 0 ? <path key={s.key} d={bar(x, y, barW, h - gap, top ? 3 : 0)} fill={s.color} /> : null
            })
            return (
              <g key={i} className={hover === i ? 'hover' : ''}>
                {parts}
                <rect x={PAD.left + bw * i} y={PAD.top} width={bw} height={ih} className="hit" onMouseEnter={() => setHover(i)} />
              </g>
            )
          })}
        </Frame>
        {hover !== null && (
          <Tip x={(PAD.left + bw * hover + bw / 2) / W}>
            <strong>{data[hover].label}</strong>
            {series.map((s) => (
              <span key={s.key}>
                {series.length > 1 && <i style={{ background: s.color }} />}
                {s.label}: {fmt(data[hover].values[s.key] ?? 0)}
                {unit ?? ''}
              </span>
            ))}
          </Tip>
        )}
      </div>
      <DataTable id={id} series={series} data={data} unit={unit} />
    </figure>
  )
}

/** Linie mit Punkten (z. B. Antwortzeit über die Zeit). */
export function Line({ title, series, data, unit }: { title: string; series: Series; data: Point[]; unit?: string }) {
  const [hover, setHover] = useState<number | null>(null)
  const [ref, W] = useWidth()
  const id = useId()
  // Fehlende Werte (undefined) sind Lücken, keine Nullen.
  const raw = data.map((d) => d.values[series.key])
  const vals = raw.map((v) => v ?? 0)
  const max = niceMax(Math.max(0, ...vals))
  const ih = H - PAD.top - PAD.bottom
  const bw = (W - PAD.left - PAD.right) / Math.max(1, data.length)
  const pt = (i: number) => [PAD.left + bw * i + bw / 2, PAD.top + ih - (vals[i] / max) * ih] as const
  const path = raw
    .map((v, i) => (v === undefined ? '' : `${i && raw[i - 1] !== undefined ? 'L' : 'M'}${pt(i)[0].toFixed(1)},${pt(i)[1].toFixed(1)}`))
    .join('')
  const single = raw.map((v, i) => v !== undefined && raw[i - 1] === undefined && raw[i + 1] === undefined)
  return (
    <figure className="chart-box" aria-describedby={id}>
      <figcaption>{title}</figcaption>
      <div className="chart-wrap" ref={ref} onMouseLeave={() => setHover(null)}>
        <Frame W={W} max={max} unit={unit} labels={data.map((d) => d.label)} title={title}>
          <path d={path} fill="none" stroke={series.color} strokeWidth={2} strokeLinejoin="round" />
          {single.map((one, i) => (one ? <circle key={i} cx={pt(i)[0]} cy={pt(i)[1]} r={3} fill={series.color} /> : null))}
          {hover !== null && raw[hover] !== undefined && (
            <>
              <line x1={pt(hover)[0]} x2={pt(hover)[0]} y1={PAD.top} y2={PAD.top + ih} className="crosshair" />
              <circle cx={pt(hover)[0]} cy={pt(hover)[1]} r={4} fill={series.color} className="ring" />
            </>
          )}
          {data.map((_, i) => (
            <rect key={i} x={PAD.left + bw * i} y={PAD.top} width={bw} height={ih} className="hit" onMouseEnter={() => setHover(i)} />
          ))}
        </Frame>
        {hover !== null && (
          <Tip x={pt(hover)[0] / W}>
            <strong>{data[hover].label}</strong>
            <span>
              {series.label}: {raw[hover] === undefined ? 'keine Daten' : `${fmt(vals[hover])}${unit ?? ''}`}
            </span>
          </Tip>
        )}
      </div>
      <DataTable id={id} series={[series]} data={data} unit={unit} />
    </figure>
  )
}

function bar(x: number, y: number, w: number, h: number, r: number) {
  if (h <= 0) return ''
  r = Math.min(r, w / 2, h)
  return `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`
}

function Tip({ x, children }: { x: number; children: React.ReactNode }) {
  return (
    <div className="chart-tip" style={{ left: `${Math.min(85, Math.max(5, x * 100))}%` }}>
      {children}
    </div>
  )
}

function Legend({ series }: { series: Series[] }) {
  return (
    <span className="legend">
      {series.map((s) => (
        <span key={s.key}>
          <i style={{ background: s.color }} />
          {s.label}
        </span>
      ))}
    </span>
  )
}

function DataTable({ id, series, data, unit }: { id: string; series: Series[]; data: Point[]; unit?: string }) {
  return (
    <details className="chart-table" id={id}>
      <summary>Als Tabelle</summary>
      <table>
        <thead>
          <tr>
            <th />
            {series.map((s) => (
              <th key={s.key}>{s.label}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {data.map((d, i) => (
            <tr key={i}>
              <td>{d.label}</td>
              {series.map((s) => (
                <td key={s.key}>{d.values[s.key] === undefined ? '–' : `${fmt(d.values[s.key] ?? 0)}${unit ?? ''}`}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </details>
  )
}
