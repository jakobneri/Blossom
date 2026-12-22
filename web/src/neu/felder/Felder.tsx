import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import type { Field, FieldSearch, FieldsResponse } from '../api-typen.ts'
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
import OffeneSeite from '../eintrag/OffeneSeite.tsx'
import { START, type Route } from '../eintrag/route.ts'
import { useMeasure } from './messen.ts'
import { fitField, fitHits, fitName, type Line, type Placed } from './satz.ts'
import { hitBlocks, searchLayout, type Bar } from './suche.ts'
import { navigate as goTo } from '../kern/router.ts'
import { useDebounced } from './zeit.ts'
import './felder.css'

interface Box {
  x: number
  y: number
  fs: number
  o: number
}

type Mode = { kind: 'start' } | { kind: 'open'; index: number } | { kind: 'search' }

interface Extra {
  box: Bar
  /** Höhe der Fläche, auf der die Felder liegen; am Handy in der Suche kleiner als das Fenster. */
  areaH: number
}

interface Scene {
  frame: Frame
  extra: Extra
  names: Box[]
  lines: Line[][]
}

const lerp = (a: number, b: number, t: number) => a + (b - a) * t
const biggest = (parts: Polygon[]): Polygon | null =>
  parts.reduce<Polygon | null>((a, b) => (!a || area(b) > area(a) ? b : a), null)
const area = (p: Polygon) =>
  Math.abs(p.reduce((sum, a, i) => sum + a[0] * p[(i + 1) % p.length][1] - p[(i + 1) % p.length][0] * a[1], 0)) / 2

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
/** Der Punkt als Kasten: ein Kreis um die Mitte, Fläche ist das ganze Fenster. */
const circle = (frame: Frame, size: Size): Extra => ({
  box: { x: frame.dot[0], y: frame.dot[1], w: frame.radius * 2, h: frame.radius * 2 },
  areaH: size.height,
})

const toneLarge = (f: Field, dark: boolean) => (dark ? f.tones.evening_large : f.tones.day_large)
const ink = (f: Field, dark: boolean) => (dark ? f.tones.text_evening : f.tones.text_day)

export default function Felder({ data, onChanged }: { data: FieldsResponse; onChanged?: () => void }) {
  const { ui, evening, dark, api } = useNeu()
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
  const [route, setRoute] = useState<Route>(() => (history.state as { neu?: Route } | null)?.neu ?? START)
  const fieldIndex = route.field === null ? -1 : fields.findIndex((f) => f.id === route.field)
  const searching = fieldIndex < 0 && !!route.search
  const mode = useMemo<Mode>(
    () => (fieldIndex >= 0 ? { kind: 'open', index: fieldIndex } : searching ? { kind: 'search' } : { kind: 'start' }),
    [fieldIndex, searching],
  )
  /** Neue Ansicht; „Zurück“ im Browser und Escape gehen einen Schritt zurück. */
  const navigate = useCallback((next: Route) => {
    history.pushState({ neu: next }, '', location.href)
    setRoute(next)
  }, [])
  const [hover, setHover] = useState(-1)
  const [dragging, setDragging] = useState(false)
  const [query, setQuery] = useState('')
  const [results, setResults] = useState<FieldSearch | null>(null)
  const inputEl = useRef<HTMLInputElement>(null)
  const barEl = useRef<HTMLFormElement>(null)

  const compact = isCompact(size)
  const scale = scaleOf(size)
  const parts = useMemo(
    () => shares(fields.map((f) => ({ weight_day: f.weight_day, weight_evening: f.weight_evening, usage: f.usage })), evening, compact),
    [fields, evening, compact],
  )

  const wanted = useDebounced(query.trim(), 200)
  useEffect(() => {
    if (!searching) {
      setResults(null)
      return
    }
    if (!wanted) {
      setResults(null)
      return
    }
    let live = true
    api.search(wanted).then((r) => live && setResults(r), () => live && setResults(null))
    return () => {
      live = false
    }
  }, [api, searching, wanted])
  useEffect(() => {
    if (searching) inputEl.current?.focus()
    else setQuery('')
  }, [searching])

  const searchParts = useMemo(() => {
    if (!results?.groups.length) return parts
    const weight = (f: Field) => results.groups.find((g) => g.field === f.id)?.share ?? 0
    return shares(fields.map((f) => ({ weight_day: weight(f), weight_evening: weight(f), usage: 1 })), false, compact)
  }, [results, fields, compact, parts])

  const frameFor = useCallback(
    (m: Mode, hovered: number): Frame => {
      if (m.kind === 'open') return openFrame(m.index, fields.length, size)
      if (m.kind === 'search') return searchLayout(searchParts, size, compact, scale).frame
      const list = hovered >= 0 ? grown(parts, hovered, ui.motion.grow.amount) : parts
      return startFrame(list, size, ui.side)
    },
    [fields.length, size, parts, ui.side, ui.motion.grow.amount, searchParts, compact, scale],
  )

  /** Namen und Text für einen Zustand. Die Lage hängt nicht vom Zeiger ab, darum wächst nur die Fläche. */
  const sceneFor = useCallback(
    (m: Mode): Scene => {
      const layout = m.kind === 'search' ? searchLayout(searchParts, size, compact, scale) : null
      const frame = layout?.frame ?? frameFor(m, -1)
      const area = layout?.area ?? size
      const extra: Extra = {
        box: layout?.bar ?? { x: frame.dot[0], y: frame.dot[1], w: frame.radius * 2, h: frame.radius * 2 },
        areaH: area.height,
      }
      const keepRadius = frame.radius + (compact ? 8 : 18) * scale
      const common = {
        size,
        measure,
        compact,
        scale,
        keepout: {
          center: frame.dot,
          radius: m.kind === 'open' || layout ? 0 : keepRadius,
          rect: layout ? {
            x: layout.bar.x - layout.bar.w / 2 - 10 * scale,
            y: layout.bar.y - layout.bar.h / 2 - 10 * scale,
            w: layout.bar.w + 20 * scale,
            h: layout.bar.h + 20 * scale,
          } : undefined,
        },
        margins: m.kind === 'open' ? { edge: 8 * scale, neighbour: 8 * scale } : { edge: compact ? 18 : 40, neighbour: compact ? 15 : 30 },
      }
      const polygons = wedges(frame, area).map(biggest)
      const names: Box[] = []
      const lines: Line[][] = []
      fields.forEach((f, i) => {
        const polygon = polygons[i]
        let placed: Placed | null = null
        if (polygon) {
          const blocks = m.kind === 'search' && results ? hitBlocks(results, f.id) : []
          placed =
            m.kind === 'search' && results && !blocks.length
              ? fitName(polygon, f.name, { ...common, fsMax: (compact ? 26 : 40) * scale })
              : blocks.length
                ? fitHits(polygon, { name: f.name, hits: blocks }, common)
                : m.kind === 'open'
              ? i === m.index
                ? null
                : fitName(polygon, f.name, { ...common, align: polygon.reduce((s, p) => s + p[0], 0) / polygon.length > size.width / 2 ? 'right' : 'left' })
              : fitField(
                  polygon,
                  {
                    name: f.name,
                    fresh: f.new_entries,
                    freshText: (count) => text('kern.new_count', { count }),
                    newest: f.newest.map((n) => ({ title: n.title, ref: { kind: n.kind, id: n.id } })),
                    topics: f.topics.map((t) => t.name),
                  },
                  common,
                )
        }
        names.push(placed ? { ...placed.name, o: 1 } : { x: 0, y: 0, fs: 10, o: 0 })
        lines.push(placed?.lines ?? [])
      })
      return { frame, names, lines, extra }
    },
    [fields, frameFor, size, measure, compact, scale, results, searchParts],
  )

  // ---------- Zeichnen ----------

  const current = useRef<{ frame: Frame; names: Box[]; extra: Extra } | null>(null)
  const raf = useRef(0)
  const animating = useRef(false)

  const paint = useCallback(
    (frame: Frame, names: Box[], m: Mode, extra: Extra = circle(frame, size)) => {
      const paths = svg.current?.querySelectorAll('path')
      wedges(frame, { width: size.width, height: extra.areaH }).forEach((poly, i) => {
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
      if (m.kind === 'open' && pageEl.current) {
        // Oberkante des Fächers: höchster Punkt, an dem eine Grenze den Fensterrand trifft.
        let top = size.height
        for (const b of frame.bounds) {
          const c = Math.cos(b)
          if (Math.abs(c) < 1e-6) continue
          const y = frame.dot[1] + (Math.sin(b) / c) * ((c < 0 ? 0 : size.width) - frame.dot[0])
          if (y > 0 && y < top) top = y
        }
        pageEl.current.style.setProperty('--fan-top', `${top.toFixed(0)}px`)
      }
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
        const b = extra.box
        dot.style.width = `${b.w.toFixed(1)}px`
        dot.style.height = `${b.h.toFixed(1)}px`
        dot.style.borderRadius = `${(Math.min(b.w, b.h) / 2).toFixed(1)}px`
        dot.style.transform = `translate(${(b.x - b.w / 2).toFixed(1)}px,${(b.y - b.h / 2).toFixed(1)}px)`
        const bar = barEl.current
        if (bar) {
          bar.style.width = dot.style.width
          bar.style.height = dot.style.height
          bar.style.transform = dot.style.transform
        }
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
      current.current = { frame, names, extra }
    },
    [size, fields, dark],
  )

  const showLines = useCallback((lines: Line[][], visible: boolean) => {
    lines.forEach((list, i) => {
      const el = lineEls.current[i]
      if (!el) return
      el.replaceChildren(
        ...list.map((l) => {
          const p = document.createElement(l.ref ? 'button' : 'p')
          if (l.ref) {
            p.setAttribute('data-ref', `${l.ref.kind}:${l.ref.id}`)
            p.setAttribute('data-field', String(i))
            p.setAttribute('type', 'button')
          }
          if (l.parts) {
            for (const part of l.parts) {
              if (part.hit) {
                const mark = document.createElement('mark')
                if (part.t.startsWith(' ')) p.append(' ')
                mark.textContent = part.t.trimStart()
                p.append(mark)
              } else p.append(part.t)
            }
          } else p.textContent = l.text
          p.className = l.kind === 'new' ? 'neu' : l.kind === 'topics' ? 'themen' : l.kind
          p.style.cssText = `${l.right ? `right:${(el.clientWidth - l.x).toFixed(1)}px` : `left:${l.x.toFixed(1)}px`};top:${l.y.toFixed(1)}px;font-size:${l.fs.toFixed(1)}px;line-height:${l.lh}px;height:${l.lh}px`
          return p
        }),
      )
      el.classList.toggle('da', visible)
    })
  }, [])

  const motionFor = useCallback(
    (kind: 'open' | 'close' | 'release' | 'grow' | 'drag_follow' | 'morph') => {
      const move = ui.motion[kind === 'morph' ? 'search_morph' : kind]
      const still = reducesMotion(ui.motion, matchMedia('(prefers-reduced-motion: reduce)').matches)
      return { curve: move.curve, duration: still ? 0 : (move.duration_ms * 100) / ui.motion.speed }
    },
    [ui.motion],
  )

  const sceneRef = useRef<Scene | null>(null)
  const lastKey = useRef('')

  /** Fährt von der gezeigten Lage zu `scene`. Text erscheint, wenn die Felder zu 93 % am Ziel sind. */
  const go = useCallback(
    (scene: Scene, m: Mode, kind: 'open' | 'close' | 'release' | 'grow' | 'morph', lines: boolean) => {
      cancelAnimationFrame(raf.current)
      const from = current.current ?? { frame: scene.frame, names: scene.names, extra: scene.extra }
      const motion = motionFor(kind)
      const to = nearest(from.frame, scene.frame)
      const toExtra = m.kind === 'search' ? scene.extra : circle(to, size)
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
        const extra: Extra = {
          box: { x: lerp(from.extra.box.x, toExtra.box.x, t), y: lerp(from.extra.box.y, toExtra.box.y, t), w: lerp(from.extra.box.w, toExtra.box.w, t), h: lerp(from.extra.box.h, toExtra.box.h, t) },
          areaH: lerp(from.extra.areaH, toExtra.areaH, t),
        }
        paint(progress === 1 ? to : frame, progress === 1 ? scene.names : names, m, progress === 1 ? toExtra : extra)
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
    const key = `${size.width}x${size.height}|${dark}|${evening}|${fields.map((f) => `${f.id}${f.name}${f.new_entries}${f.usage}${f.newest.map((n) => n.id).join()}`).join()}|${ui.side}|${heading.family}`
    const modeChanged = modeRef.current !== mode
    const before = modeRef.current.kind
    modeRef.current = mode
    const scene = sceneFor(mode)
    if (modeChanged && current.current) go(scene, mode, mode.kind === 'open' ? 'open' : mode.kind === 'search' || before === 'search' ? 'morph' : 'close', true)
    else if (key !== lastKey.current || !current.current) {
      go(scene, mode, 'release', false)
      showLines(scene.lines, true)
    }
    lastKey.current = key
    // Ohne Hover und Ziehen: die gehören nicht zum Zustand.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, fontsReady, size, dark, evening, fields, ui.side, heading.family])

  // Neue Treffer: Felder wachsen oder schrumpfen nach ihrem Anteil.
  const shownResults = useRef<FieldSearch | null>(null)
  useLayoutEffect(() => {
    if (shownResults.current === results) return
    shownResults.current = results
    if (mode.kind !== 'search' || !current.current || !fontsReady) return
    go(sceneFor(mode), mode, 'morph', true)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [results])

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
    paint(frame, sceneRef.current.names.map((b) => ({ ...b, x: b.x + dx, y: b.y + dy })), mode, circle(frame, size))
  }

  const onDotUp = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d || d.id !== e.pointerId) return
    drag.current = null
    setDragging(false)
    const scene = sceneRef.current
    if (!d.moved) {
      if (mode.kind === 'start') navigate({ field: null, topic: null, entry: null, search: true })
      suppressClick.current = true
      setTimeout(() => (suppressClick.current = false), 0)
      return
    }
    if (!scene || !current.current) return
    const shares = areaShares(current.current.frame, size)
    const best = shares.indexOf(Math.max(...shares))
    if (shares[best] >= OPEN_SHARE) navigate({ field: fields[best].id, topic: null, entry: null })
    else go(scene, mode, 'release', true)
    // Der Klick nach dem Ziehen zählt nicht als Tippen.
    suppressClick.current = true
    setTimeout(() => (suppressClick.current = false), 0)
  }

  const suppressClick = useRef(false)

  const openField = (index: number) => navigate({ field: fields[index].id, topic: null, entry: null })

  useEffect(() => {
    const back = () => setRoute((history.state as { neu?: Route } | null)?.neu ?? START)
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && (history.state as { neu?: Route } | null)?.neu) history.back()
      if (e.key.length === 1 && !e.metaKey && !e.ctrlKey && !e.altKey && !(e.target as HTMLElement).closest('input, textarea, [contenteditable]') && !(history.state as { neu?: Route } | null)?.neu && modeRef.current.kind === 'start') {
        history.pushState({ neu: { field: null, topic: null, entry: null, search: true } }, '', location.href)
        setRoute({ field: null, topic: null, entry: null, search: true })
        setQuery(e.key)
        e.preventDefault()
      }
    }
    addEventListener('popstate', back)
    addEventListener('keydown', key)
    return () => {
      removeEventListener('popstate', back)
      removeEventListener('keydown', key)
    }
  }, [])

  const onStageClick = (e: React.MouseEvent) => {
    if (suppressClick.current || !current.current) return
    const ref = (e.target as HTMLElement).closest<HTMLElement>('[data-ref]')
    if (ref) {
      const [kind, id] = ref.dataset.ref!.split(':')
      navigate({ field: fields[Number(ref.dataset.field)].id, topic: null, entry: { kind: kind as 'note' | 'knowledge', id } })
      return
    }
    if ((e.target as HTMLElement).closest('button, a, .seite, form')) return
    const at = fieldAt(current.current.frame, pointOf(e))
    if (mode.kind !== 'open' || at !== mode.index) openField(at)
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
      className={`buehne${dragging ? ' zieht' : ''}${open ? ' offen' : ''}${searching ? ' suchen' : ''}`}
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
          <OffeneSeite
            field={open}
            fields={fields}
            route={route}
            go={navigate}
            size={size}
            compact={compact}
            scale={scale}
            onRead={() => onChanged?.()}
          />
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
        onClick={(e) => {
          if (e.detail === 0 && mode.kind === 'start') navigate({ field: null, topic: null, entry: null, search: true })
        }}
        tabIndex={mode.kind === 'search' ? -1 : 0}
        hidden={false}
      >
        <span className="strich" aria-hidden="true" />
      </button>
      {searching && (
        <form ref={barEl} className="leiste" role="search" onSubmit={(e) => e.preventDefault()}>
          <input
            ref={inputEl}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={text('suche.placeholder')}
            aria-label={text('suche.label')}
            autoComplete="off"
            spellCheck={false}
          />
          {!query && (
            <button type="button" className="einst" onClick={() => goTo('einstellungen')}>
              {text('suche.settings')}
            </button>
          )}
          {query && wanted === query.trim() && results && !results.groups.length && <span className="leer">{text('suche.none')}</span>}
        </form>
      )}
      {unassigned > 0 && !open && !searching && (
        <button ref={hintEl} type="button" className="hinweis" hidden={dragging}>
          {text('kern.unassigned', { count: unassigned })}
        </button>
      )}
    </main>
  )
}
