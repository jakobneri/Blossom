// Kurve einer Bewegung: vier fertige Kurven, Ziehpunkte und eine Vorschau mit Beispielfeld.
import { useEffect, useRef, type PointerEvent } from 'react'
import type { Curve } from '../api-typen.ts'
import { text, type TextKey } from '../texte/index.ts'

export const PRESETS: [name: TextKey, curve: Curve][] = [
  ['einstellungen.curve.soft', [0.25, 1, 0.5, 1]],
  ['einstellungen.curve.linear', [0, 0, 1, 1]],
  ['einstellungen.curve.swing', [0.76, 0, 0.24, 1]],
  ['einstellungen.curve.spring', [0.34, 1.56, 0.64, 1]],
]

const SIZE = 168
const PAD = 14
const Y_MIN = -1
const Y_MAX = 2
const round = (v: number) => Math.round(v * 100) / 100
const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v))
const px = (x: number) => PAD + x * (SIZE - 2 * PAD)
const py = (y: number) => PAD + (1 - (y - Y_MIN) / (Y_MAX - Y_MIN)) * (SIZE - 2 * PAD)

export const sameCurve = (a: Curve, b: Curve) => a.every((v, i) => Math.abs(v - b[i]) < 0.005)

export default function CurveEditor({
  curve,
  duration,
  onChange,
  label,
}: {
  curve: Curve
  duration: number
  onChange: (curve: Curve) => void
  label: string
}) {
  const svg = useRef<SVGSVGElement>(null)
  const drag = useRef<0 | 1 | null>(null)

  const move = (e: PointerEvent) => {
    if (drag.current === null || !svg.current) return
    const box = svg.current.getBoundingClientRect()
    const scale = SIZE / box.width
    const x = clamp((((e.clientX - box.left) * scale - PAD) / (SIZE - 2 * PAD)), 0, 1)
    const y = clamp(Y_MIN + (1 - ((e.clientY - box.top) * scale - PAD) / (SIZE - 2 * PAD)) * (Y_MAX - Y_MIN), Y_MIN, Y_MAX)
    const next = [...curve] as Curve
    next[drag.current * 2] = round(x)
    next[drag.current * 2 + 1] = round(y)
    onChange(next)
  }

  const handle = (i: 0 | 1) => {
    const [x, y] = [curve[i * 2], curve[i * 2 + 1]]
    const [ox, oy] = i === 0 ? [0, 0] : [1, 1]
    return (
      <g key={i}>
        <line x1={px(ox)} y1={py(oy)} x2={px(x)} y2={py(y)} className="curve-arm" />
        <circle
          cx={px(x)}
          cy={py(y)}
          r={9}
          className="curve-handle"
          tabIndex={0}
          role="slider"
          aria-label={`${label}, ${i + 1}`}
          aria-valuetext={`${x}, ${y}`}
          onPointerDown={(e) => {
            drag.current = i
            e.currentTarget.setPointerCapture(e.pointerId)
          }}
          onPointerUp={() => (drag.current = null)}
          onPointerMove={move}
          onKeyDown={(e) => {
            const d = { ArrowLeft: [-0.05, 0], ArrowRight: [0.05, 0], ArrowUp: [0, 0.05], ArrowDown: [0, -0.05] }[e.key]
            if (!d) return
            e.preventDefault()
            const next = [...curve] as Curve
            next[i * 2] = round(clamp(x + d[0], 0, 1))
            next[i * 2 + 1] = round(clamp(y + d[1], Y_MIN, Y_MAX))
            onChange(next)
          }}
        />
      </g>
    )
  }

  const [x1, y1, x2, y2] = curve
  const path = `M ${px(0)} ${py(0)} C ${px(x1)} ${py(y1)}, ${px(x2)} ${py(y2)}, ${px(1)} ${py(1)}`
  return (
    <div className="curve">
      <div className="presets" role="group" aria-label={text('einstellungen.curve.presets')}>
        {PRESETS.map(([name, c]) => (
          <button key={name} type="button" aria-pressed={sameCurve(curve, c)} onClick={() => onChange(c)}>
            {text(name)}
          </button>
        ))}
      </div>
      <svg ref={svg} viewBox={`0 0 ${SIZE} ${SIZE}`} className="curve-plot" onPointerMove={move} onPointerUp={() => (drag.current = null)}>
        <rect x={px(0)} y={py(1)} width={px(1) - px(0)} height={py(0) - py(1)} className="curve-box" />
        <path d={path} className="curve-line" />
        {handle(0)}
        {handle(1)}
      </svg>
      <Preview curve={curve} duration={duration} />
    </div>
  )
}

/** Beispielfeld: wächst mit der Kurve und fällt zurück; wiederholt sich, solange sich nichts ändert. */
function Preview({ curve, duration }: { curve: Curve; duration: number }) {
  const bar = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const el = bar.current
    if (!el) return
    const ms = Math.max(1, duration)
    const animation = el.animate([{ width: '28%' }, { width: '100%' }], {
      duration: ms,
      delay: 150,
      endDelay: 450,
      direction: 'alternate',
      iterations: Infinity,
      easing: `cubic-bezier(${curve.join(',')})`,
    })
    return () => animation.cancel()
  }, [curve, duration])
  return (
    <div className="curve-preview" aria-hidden="true">
      <div ref={bar} className="curve-bar">{text('einstellungen.curve.example')}</div>
    </div>
  )
}
