import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import type { Field, FieldsResponse } from '../api-typen.ts'
import { useNeu } from '../kern/kontext.ts'
import { BODY_FONTS, HEADING_FONTS } from '../kern/schriften.ts'
import { reducesMotion } from '../kern/tokens.ts'
import { text } from '../texte/index.ts'
import {
  OPEN_SHARE,
  areaShares,
  dragFrame,
  ease,
  fieldAt,
  grown,
  interpolate,
  isCompact,
  nearest,
  openFrame,
  scaleOf,
  settledAt,
  shares,
  startFrame,
  wedges,
  type Frame,
  type Point,
  type Polygon,
  type Size,
} from './engine.ts'
import { fitField, fitName, type Line, type Measure, type Placed } from './satz.ts'
import './felder.css'

interface Box {
  x: number
  y: number
  fs: number
  o: number
}

type Mode = { kind: 'start' } | { kind: 'open'; index: number }

interface Scene {
  frame: Frame
  names: Box[]
  lines: Line[][]
}

const lerp = (a: number, b: number, t: number) => a + (b - a) * t
const biggest = (parts: Polygon[]): Polygon | null =>
  parts.reduce<Polygon | null>((a, b) => (!a || area(b) > area(a) ? b : a), null)
const area = (p: Polygon) =>
  Math.abs(p.reduce((sum, a, i) => sum + a[0] * p[(i + 1) % p.length][1] - p[(i + 1) % p.length][0] * a[1], 0)) / 2

/** Breiten per DOM gemessen, damit Schriftform, Laufweite und Dehnung stimmen. Ergebnisse bleiben im Cache. */
function useMeasure(heading: string, body: string): Measure {
  return useMemo(() => {
    const probe = document.createElement('span')
    probe.setAttribute('aria-hidden', 'true')
    probe.style.cssText =
      'position:absolute;visibility:hidden;white-space:pre;left:-9999px;top:0;font-size:100px;line-height:1;pointer-events:none'
    document.body.append(probe)
    const cache = new Map<string, number>()
    const measure = (key: string, css: string, value: string) => {
      const id = `${key}|${value}`
      let width = cache.get(id)
      if (width === undefined) {
        probe.style.cssText += `;${css}`
        probe.textContent = value
        width = probe.getBoundingClientRect().width
        cache.set(id, width)
      }
      return width
    }
    const headingCss = `font-family:${heading};font-weight:var(--heading-weight);font-stretch:var(--heading-stretch);letter-spacing:var(--heading-spacing)`
    const bodyCss = `font-family:${body};letter-spacing:normal;font-stretch:100%`
    return {
      name: (value) => measure('h', headingCss, value),
      body: (value, bold) => measure(bold ? 'b' : 'r', `${bodyCss};font-weight:${bold ? 700 : 500}`, value),
    }
    // Der Cache gilt je Schriftpaar; neue Schrift = neues Messgerät.
  }, [heading, body])
}

function useSize(ref: React.RefObject<HTMLElement | null>): Size {
  const [size, setSize] = useState<Size>({ width: window.innerWidth, height: window.innerHeight })
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const read = () => {
      const r = el.getBoundingClientRect()
      setSize((s) => (s.width === r.width && s.height === r.height ? s : { width: r.width, height: r.height }))
    }
    read()
    const observer = new ResizeObserver(read)
    observer.observe(el)
    return () => observer.disconnect()
  }, [ref])
  return size
}

/** Wartet, bis die Schriften geladen sind, und meldet es einmal. */
function useFontsReady(families: string[]): boolean {
  const [loaded, setLoaded] = useState('')
  const key = families.join('|')
  useEffect(() => {
    let active = true
    const loads = [`700 20px ${families[0]}`, `500 20px ${families[1]}`, `700 20px ${families[1]}`].map((f) =>
      document.fonts.load(f, 'Aa'),
    )
    Promise.allSettled(loads).then(() => active && setLoaded(key))
    return () => {
      active = false
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key])
  return loaded === key
}

const tone = (f: Field, dark: boolean) => (dark ? f.tones.evening : f.tones.day)
const toneLarge = (f: Field, dark: boolean) => (dark ? f.tones.evening_large : f.tones.day_large)
const ink = (f: Field, dark: boolean) => (dark ? f.tones.text_evening : f.tones.text_day)

export default function Felder({ data }: { data: FieldsResponse }) {
  const { ui, evening, dark } = useNeu()
  const fields = data.fields
  const stage = useRef<HTMLElement>(null)
  const svg = useRef<SVGSVGElement>(null)
  const dotEl = useRef<HTMLButtonElement>(null)
  const hintEl = useRef<HTMLButtonElement>(null)
  const nameEls = useRef<(HTMLHeadingElement | null)[]>([])
  const lineEls = useRef<(HTMLDivElement | null)[]>([])
  const pageEl = useRef<HTMLElement>(null)
  const size = useSize(stage)
  const heading = HEADING_FONTS[ui.fonts.heading] ?? HEADING_FONTS.heros
  const bodyFamily = (BODY_FONTS[ui.fonts.body] ?? BODY_FONTS.atkinson).family
  const fontsReady = useFontsReady([heading.family, bodyFamily])
  const measure = useMeasure(heading.family, bodyFamily)
  const [mode, setMode] = useState<Mode>({ kind: 'start' })
  const [hover, setHover] = useState(-1)
  const [dragging, setDragging] = useState(false)

  const compact = isCompact(size)
  const scale = scaleOf(size)
  const parts = useMemo(
    () => shares(fields.map((f) => ({ weight_day: f.weight_day, weight_evening: f.weight_evening, usage: f.usage })), evening, compact),
    [fields, evening, compact],
  )

  const frameFor = useCallback(
    (m: Mode, hovered: number): Frame => {
      if (m.kind === 'open') return openFrame(m.index, fields.length, size)
      const list = hovered >= 0 ? grown(parts, hovered, ui.motion.grow.amount) : parts
      return startFrame(list, size, ui.side)
    },
    [fields.length, size, parts, ui.side, ui.motion.grow.amount],
  )

  /** Namen und Text für einen Zustand. Die Lage hängt nicht vom Zeiger ab, darum wächst nur die Fläche. */
  const sceneFor = useCallback(
    (m: Mode): Scene => {
      const frame = frameFor(m, -1)
      const keepRadius = frame.radius + (compact ? 8 : 18) * scale
      const common = {
        size,
        measure,
        compact,
        scale,
        keepout: { center: frame.dot, radius: m.kind === 'open' ? 0 : keepRadius },
        margins: m.kind === 'open' ? { edge: 8 * scale, neighbour: 8 * scale } : { edge: compact ? 18 : 40, neighbour: compact ? 15 : 30 },
      }
      const polygons = wedges(frame, size).map(biggest)
      const names: Box[] = []
      const lines: Line[][] = []
      fields.forEach((f, i) => {
        const polygon = polygons[i]
        let placed: Placed | null = null
        if (polygon) {
          placed =
            m.kind === 'open'
              ? i === m.index
                ? null
                : fitName(polygon, f.name, common)
              : fitField(
                  polygon,
                  {
                    name: f.name,
                    fresh: f.new_entries,
                    freshText: (count) => text('kern.new_count', { count }),
                    topics: f.topics.map((t) => t.name),
                  },
                  common,
                )
        }
        names.push(placed ? { ...placed.name, o: 1 } : { x: 0, y: 0, fs: 10, o: 0 })
        lines.push(placed?.lines ?? [])
      })
      return { frame, names, lines }
    },
    [fields, frameFor, size, measure, compact, scale],
  )

  // ---------- Zeichnen ----------

  const current = useRef<{ frame: Frame; names: Box[] } | null>(null)
  const raf = useRef(0)
  const animating = useRef(false)

  const paint = useCallback(
    (frame: Frame, names: Box[], m: Mode) => {
      const paths = svg.current?.querySelectorAll('path')
      wedges(frame, size).forEach((poly, i) => {
        const path = paths?.[i]
        if (!path) return
        path.setAttribute('d', poly.map((p) => `M${p.map((q) => `${q[0].toFixed(1)} ${q[1].toFixed(1)}`).join('L')}Z`).join(''))
        const share = poly.reduce((sum, p) => sum + area(p), 0) / (size.width * size.height)
        const large = Math.round(Math.min(1, Math.max(0, (share - 0.34) / 0.36)) * 100)
        path.style.fill = `color-mix(in oklab, ${toneLarge(fields[i], dark)} ${large}%, ${tone(fields[i], dark)})`
        if (m.kind === 'open' && i === m.index && pageEl.current && poly[0]) {
          const biggestPart = biggest([poly[0], ...poly.slice(1)])
          if (biggestPart)
            pageEl.current.style.clipPath = `polygon(${biggestPart.map((q) => `${q[0].toFixed(1)}px ${q[1].toFixed(1)}px`).join(',')})`
        }
      })
      names.forEach((b, i) => {
        const el = nameEls.current[i]
        if (!el) return
        el.style.fontSize = `${b.fs.toFixed(2)}px`
        el.style.transform = `translate(${b.x.toFixed(1)}px,${b.y.toFixed(1)}px)`
        el.style.opacity = String(b.o)
        el.style.pointerEvents = b.o > 0.5 ? 'auto' : 'none'
      })
      const dot = dotEl.current
      if (dot) {
        const d = frame.radius * 2
        dot.style.width = dot.style.height = `${d.toFixed(1)}px`
        dot.style.transform = `translate(${(frame.dot[0] - frame.radius).toFixed(1)}px,${(frame.dot[1] - frame.radius).toFixed(1)}px)`
      }
      const hint = hintEl.current
      if (hint) {
        const wide = hint.offsetWidth
        const high = Math.max(44, hint.offsetHeight)
        const gap = 10
        const below = frame.dot[1] + frame.radius + gap + high < size.height
        const y = below ? frame.dot[1] + frame.radius + gap : frame.dot[1] - frame.radius - gap - high
        const x = Math.min(Math.max(8, frame.dot[0] - wide / 2), size.width - wide - 8)
        hint.style.transform = `translate(${x.toFixed(1)}px,${Math.max(8, y).toFixed(1)}px)`
      }
      current.current = { frame, names }
    },
    [size, fields, dark],
  )

  const showLines = useCallback((lines: Line[][], visible: boolean) => {
    lines.forEach((list, i) => {
      const el = lineEls.current[i]
      if (!el) return
      el.replaceChildren(
        ...list.map((l) => {
          const p = document.createElement('p')
          p.textContent = l.text
          p.className = l.kind === 'new' ? 'neu' : 'themen'
          p.style.cssText = `left:${l.x.toFixed(1)}px;top:${l.y.toFixed(1)}px;font-size:${l.fs.toFixed(1)}px;line-height:${l.lh}px;height:${l.lh}px`
          return p
        }),
      )
      el.classList.toggle('da', visible)
    })
  }, [])

  const motionFor = useCallback(
    (kind: 'open' | 'close' | 'release' | 'grow' | 'drag_follow') => {
      const move = ui.motion[kind]
      const still = reducesMotion(ui.motion, matchMedia('(prefers-reduced-motion: reduce)').matches)
      return { curve: move.curve, duration: still ? 0 : (move.duration_ms * 100) / ui.motion.speed }
    },
    [ui.motion],
  )

  const sceneRef = useRef<Scene | null>(null)
  const lastKey = useRef('')

  /** Fährt von der gezeigten Lage zu `scene`. Text erscheint, wenn die Felder zu 93 % am Ziel sind. */
  const go = useCallback(
    (scene: Scene, m: Mode, kind: 'open' | 'close' | 'release' | 'grow', lines: boolean) => {
      cancelAnimationFrame(raf.current)
      const from = current.current ?? { frame: scene.frame, names: scene.names }
      const motion = motionFor(kind)
      const to = nearest(from.frame, scene.frame)
      const wait = settledAt(motion.curve)
      sceneRef.current = scene
      animating.current = motion.duration > 0
      if (lines) showLines(scene.lines, false)
      if (kind === 'grow') showLines(scene.lines, true)
      const begin = performance.now()
      let shown = kind === 'grow'
      const step = (now: number) => {
        const progress = motion.duration ? Math.min(1, (now - begin) / motion.duration) : 1
        const t = ease(motion.curve, progress)
        const frame = interpolate(from.frame, to, t, size)
        const names = scene.names.map((b, i) => {
          const a = from.names[i] ?? b
          return { x: lerp(a.x, b.x, t), y: lerp(a.y, b.y, t), fs: Math.max(1, lerp(a.fs, b.fs, t)), o: lerp(a.o, b.o, Math.min(1, Math.max(0, t))) }
        })
        paint(progress === 1 ? to : frame, progress === 1 ? scene.names : names, m)
        if (!shown && lines && progress >= wait) {
          shown = true
          showLines(scene.lines, true)
        }
        if (progress < 1) raf.current = requestAnimationFrame(step)
        else {
          animating.current = false
          if (lines) showLines(scene.lines, true)
        }
      }
      step(begin)
    },
    [motionFor, paint, showLines, size],
  )

  // Neu aufbauen, wenn sich Daten, Größe, Schrift oder Zeit ändern: ohne Bewegung, nur beim Wechsel des Zustands mit.
  const modeRef = useRef<Mode>(mode)
  useLayoutEffect(() => {
    if (!fontsReady || size.width === 0) return
    const key = `${size.width}x${size.height}|${dark}|${evening}|${fields.map((f) => `${f.id}${f.name}${f.new_entries}${f.usage}`).join()}|${ui.side}|${heading.family}`
    const modeChanged = modeRef.current !== mode
    modeRef.current = mode
    const scene = sceneFor(mode)
    if (modeChanged && current.current) go(scene, mode, mode.kind === 'open' ? 'open' : 'close', true)
    else if (key !== lastKey.current || !current.current) {
      go(scene, mode, 'release', false)
      showLines(scene.lines, true)
    }
    lastKey.current = key
    // Ohne Hover und Ziehen: die gehören nicht zum Zustand.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, fontsReady, size, dark, evening, fields, ui.side, heading.family])

  useEffect(() => () => cancelAnimationFrame(raf.current), [])

  // ---------- Zeiger ----------

  const growTo = useCallback(
    (index: number) => {
      if (mode.kind !== 'start' || !sceneRef.current) return
      const base = sceneRef.current
      const frame = frameFor(mode, index)
      go({ ...base, frame }, mode, 'grow', false)
    },
    [mode, frameFor, go],
  )

  const drag = useRef<{ id: number; from: Point; moved: boolean; offset: Point } | null>(null)

  const pointOf = (e: { clientX: number; clientY: number }): Point => {
    const r = stage.current!.getBoundingClientRect()
    return [e.clientX - r.left, e.clientY - r.top]
  }

  const onDotDown = (e: React.PointerEvent) => {
    if (mode.kind !== 'start' || !current.current) return
    e.currentTarget.setPointerCapture(e.pointerId)
    const dot = current.current.frame.dot
    const p = pointOf(e)
    drag.current = { id: e.pointerId, from: p, moved: false, offset: [dot[0] - p[0], dot[1] - p[1]] }
    cancelAnimationFrame(raf.current)
  }

  const onDotMove = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d || d.id !== e.pointerId || !sceneRef.current) return
    const p = pointOf(e)
    if (!d.moved && Math.hypot(p[0] - d.from[0], p[1] - d.from[1]) < 6) return
    if (!d.moved) {
      d.moved = true
      setDragging(true)
      showLines(sceneRef.current.lines, false)
    }
    const base = frameFor(mode, -1)
    const frame = dragFrame(base, [p[0] + d.offset[0], p[1] + d.offset[1]], size)
    // Die Namen ziehen mit, damit sie in ihrem Feld bleiben.
    const dx = frame.dot[0] - base.dot[0]
    const dy = frame.dot[1] - base.dot[1]
    paint(frame, sceneRef.current.names.map((b) => ({ ...b, x: b.x + dx, y: b.y + dy })), mode)
  }

  const onDotUp = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d || d.id !== e.pointerId) return
    drag.current = null
    setDragging(false)
    const scene = sceneRef.current
    if (!d.moved || !scene || !current.current) return
    const shares = areaShares(current.current.frame, size)
    const best = shares.indexOf(Math.max(...shares))
    if (shares[best] >= OPEN_SHARE) setMode({ kind: 'open', index: best })
    else go(scene, mode, 'release', true)
    // Der Klick nach dem Ziehen zählt nicht als Tippen.
    suppressClick.current = true
    setTimeout(() => (suppressClick.current = false), 0)
  }

  const suppressClick = useRef(false)

  const openField = (index: number) => setMode({ kind: 'open', index })

  // „Zurück“ im Browser und Escape schließen das Feld.
  useEffect(() => {
    if (mode.kind !== 'open') return
    history.pushState({ neuFeld: true }, '', location.href)
    const back = () => setMode({ kind: 'start' })
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') history.back()
    }
    addEventListener('popstate', back)
    addEventListener('keydown', key)
    return () => {
      removeEventListener('popstate', back)
      removeEventListener('keydown', key)
    }
  }, [mode.kind])

  const onStageClick = (e: React.MouseEvent) => {
    if (suppressClick.current || mode.kind !== 'start' || !current.current) return
    if ((e.target as HTMLElement).closest('button')) return
    openField(fieldAt(current.current.frame, pointOf(e)))
  }

  const onStageMove = (e: React.PointerEvent) => {
    if (e.pointerType !== 'mouse' || drag.current || mode.kind !== 'start' || animating.current || !current.current) return
    const i = fieldAt(current.current.frame, pointOf(e))
    if (i !== hover) {
      setHover(i)
      growTo(i)
    }
  }

  const onStageLeave = () => {
    if (hover >= 0) {
      setHover(-1)
      growTo(-1)
    }
  }

  const open = mode.kind === 'open' ? fields[mode.index] : null
  const unassigned = data.unassigned.entries

  return (
    <main
      ref={stage}
      className={`buehne${dragging ? ' zieht' : ''}${open ? ' offen' : ''}`}
      aria-label={text('kern.fields')}
      onClick={onStageClick}
      onPointerMove={onStageMove}
      onPointerLeave={onStageLeave}
    >
      <svg ref={svg} aria-hidden="true" width={size.width} height={size.height}>
        {fields.map((f) => (
          <path key={f.id} style={{ fill: tone(f, dark) }} />
        ))}
      </svg>
      {fields.map((f, i) => (
        <div key={f.id} className="feld" style={{ color: ink(f, dark) } as CSSProperties}>
          <h2 ref={(el) => void (nameEls.current[i] = el)} className="name">
            <button type="button" onClick={() => openField(i)}>
              {f.name}
            </button>
          </h2>
          <div ref={(el) => void (lineEls.current[i] = el)} className="fluss" />
        </div>
      ))}
      {open && (
        <section ref={pageEl} className="seite" style={{ color: ink(open, dark) }} aria-label={open.name}>
          <h1>{open.name}</h1>
          <ul>
            {open.topics.map((t) => (
              <li key={t.id}>
                {t.name}
                {t.new_entries > 0 && <mark>{text('kern.new_count', { count: t.new_entries })}</mark>}
              </li>
            ))}
          </ul>
          <button type="button" className="zurueck" onClick={() => history.back()}>
            {text('felder.back')}
          </button>
        </section>
      )}
      <button
        ref={dotEl}
        type="button"
        className="punkt"
        aria-label={text('felder.dot')}
        onPointerDown={onDotDown}
        onPointerMove={onDotMove}
        onPointerUp={onDotUp}
        onPointerCancel={onDotUp}
      >
        <span className="strich" aria-hidden="true" />
      </button>
      {unassigned > 0 && !open && (
        <button ref={hintEl} type="button" className="hinweis" hidden={dragging}>
          {text('kern.unassigned', { count: unassigned })}
        </button>
      )}
    </main>
  )
}
