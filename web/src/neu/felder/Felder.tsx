import { Suspense, lazy, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import type { Field, FieldSearch, FieldsResponse } from '../api-typen.ts'
import { useNeu } from '../kern/kontext.ts'
import { BODY_FONTS, CODE_FONTS, HEADING_FONTS } from '../kern/schriften.ts'
import { reducesMotion } from '../kern/tokens.ts'
import { text } from '../texte/index.ts'
import {
  OPEN_SHARE,
  area,
  areaShares,
  cutouts,
  dragFrame,
  ease,
  fieldAt,
  grown,
  interpolate,
  isCompact,
  nearest,
  scaleOf,
  settledAt,
  shares,
  startFrame,
  wedges,
  type Frame,
  type Point,
  type Size,
} from './engine.ts'
import OffeneSeite from '../eintrag/OffeneSeite.tsx'
import { START, type Notice, type Route } from '../eintrag/route.ts'
import type { Act } from './fluss.ts'
import Leiste, { type Pill, type Tool } from './Leiste.tsx'
import { useMeasure } from './messen.ts'
import { useSaving } from './speichern.ts'
import { barSize, type Bar } from './suche.ts'
import { biggest, buildScene, circle, dragScene, type Box, type Mode, type Scene, type SceneInput, type Typing, type TypingGroup } from './szene.ts'
import { rowNode } from './zeichnen.ts'
import { draftTargets, isNote, mustAsk, pickTargets, splitNote } from './ziele.ts'
import { navigate as goTo } from '../kern/router.ts'
import { useDebounced, useSuggest } from './zeit.ts'
import type { CodeHit } from '../kern/api.ts'
import { copyText } from '../eintrag/text.tsx'
import Lose from '../eintrag/Lose.tsx'
import './felder.css'

const Code = lazy(() => import('../eintrag/Code.tsx'))

const lerp = (a: number, b: number, t: number) => a + (b - a) * t

/**
 * Zwischenbild eines Namens. Weite Wege würden sich kreuzen: Dort blendet der Name aus und am Ziel wieder
 * ein, außer er `stays`.
 */
function travel(a: Box, b: Box, t: number, progress: number, far: number, stays: boolean): Box {
  const out = 1 - progress / 0.3
  if (!b.o) return { ...a, o: a.o * Math.max(0, out) }
  if (a.o && (stays || Math.hypot(a.x - b.x, a.y - b.y) < far)) return { x: lerp(a.x, b.x, t), y: lerp(a.y, b.y, t), fs: Math.max(1, lerp(a.fs, b.fs, t)), o: lerp(a.o, b.o, t) }
  if (progress < 0.42 && a.o) return { ...a, o: a.o * Math.max(0, out) }
  return { ...b, o: b.o * Math.min(1, Math.max(0, (progress - 0.5) / 0.3)) }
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

/** Text läuft entlang einer Kante des Fächers aus: ab `from` px über ihr sichtbar, ab `to` px ganz. */
function fade(dot: Point, bound: number, { width, height }: Size, from: number, to: number): string {
  const side = Math.cos(bound) > 0 ? 1 : -1
  const [nx, ny] = [side * Math.sin(bound), -side * Math.cos(bound)]
  const turn = Math.atan2(nx, -ny)
  const length = Math.abs(width * Math.sin(turn)) + Math.abs(height * Math.cos(turn))
  const at = (dot[0] - width / 2) * nx + (dot[1] - height / 2) * ny + length / 2
  return `linear-gradient(${turn.toFixed(4)}rad,transparent ${(at + from).toFixed(1)}px,#000 ${(at + to).toFixed(1)}px)`
}

/**
 * Höhe, die neben einer Bildschirmtastatur frei bleibt. Schiebt der Browser den sichtbaren Ausschnitt
 * (iOS, ältere Chrome-Fassungen), folgt die Bühne ihm, damit die Leiste nicht aus dem Bild rutscht.
 */
function useVisibleHeight(height: number): number {
  const [free, setFree] = useState(Infinity)
  useEffect(() => {
    const view = window.visualViewport
    if (!view) return
    const root = document.documentElement
    const read = () => {
      // Wer hineinzoomt, verkleinert den Ausschnitt ebenfalls; das ist keine Tastatur.
      const keyboard = view.scale <= 1.01
      setFree(keyboard ? view.height : Infinity)
      root.style.setProperty('--vv-top', keyboard ? `${view.offsetTop}px` : '0px')
    }
    read()
    view.addEventListener('resize', read)
    view.addEventListener('scroll', read)
    return () => {
      view.removeEventListener('resize', read)
      view.removeEventListener('scroll', read)
      root.style.removeProperty('--vv-top')
    }
  }, [])
  return Math.min(height, free)
}

/** `myFunction`, `Store::open`, `main.rs` oder `run()`: So schreibt man nur Code. */
const looksLikeCode = (q: string) => /[a-z][A-Z]|_|\(|::|^\w+\.\w+$/.test(q)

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
  const codeFamily = (CODE_FONTS[ui.fonts.code] ?? CODE_FONTS['atkinson-mono']).family
  const fontsReady = useFontsReady([heading.family, bodyFamily])
  const measure = useMeasure(heading.family, bodyFamily, codeFamily)
  const [route, setRoute] = useState<Route>(() => (history.state as { neu?: Route } | null)?.neu ?? START)
  const fieldIndex = route.field === null ? -1 : fields.findIndex((f) => f.id === route.field)
  const pick = fieldIndex < 0 ? (route.pick ?? null) : null
  /** Eine Seite ohne Feld: nicht zugeordnete Einträge oder Code. */
  const paged = fieldIndex < 0 && !pick && (!!route.loose || !!route.code)
  const searching = fieldIndex < 0 && !pick && !paged && !!route.search
  const typing = searching || !!pick
  const mode = useMemo<Mode>(
    () => (fieldIndex >= 0 ? { kind: 'open', index: fieldIndex } : pick ? { kind: 'pick' } : paged ? { kind: 'page' } : searching ? { kind: 'search' } : { kind: 'start' }),
    [fieldIndex, searching, pick, paged],
  )
  const [notice, setNotice] = useState<Notice | null>(null)
  const queryNow = useRef('')
  /** Neue Ansicht; „Zurück“ im Browser und Escape gehen einen Schritt zurück. */
  const navigate = useCallback((next: Route) => {
    const now = (history.state as { neu?: Route } | null)?.neu
    if (now?.search) history.replaceState({ neu: { ...now, query: queryNow.current } }, '', location.href)
    history.pushState({ neu: next }, '', location.href)
    setNotice(null)
    setRoute(next)
  }, [])
  const landing = useRef<Route | null>(null)
  /** Ziel nach Speichern und Zuordnen: „Zurück“ soll nicht wieder in die Zielwahl führen. */
  const finish = useCallback((next: Route) => {
    const now = (history.state as { neu?: Route } | null)?.neu
    if (now?.pick && !now.pick.loose) {
      landing.current = next
      history.back()
      return
    }
    history.replaceState({ neu: next }, '', location.href)
    setRoute(next)
  }, [])
  const [hover, setHover] = useState(-1)
  const [dragging, setDragging] = useState(false)
  const [query, setQuery] = useState(route.query ?? '')
  useEffect(() => {
    queryNow.current = query
  }, [query])
  const [results, setResults] = useState<FieldSearch | null>(null)
  const inputEl = useRef<HTMLTextAreaElement>(null)
  const barEl = useRef<HTMLFormElement>(null)

  const compact = isCompact(size)
  const scale = scaleOf(size)
  const visible = useVisibleHeight(size.height)
  const parts = useMemo(
    () => shares(fields.map((f) => ({ weight_day: f.weight_day, weight_evening: f.weight_evening, usage: f.usage })), evening, compact),
    [fields, evening, compact],
  )

  // ---------- Leiste: suchen, speichern, Ziel wählen ----------

  const [filter, setFilter] = useState('')
  /** Feld, das bei der Zielwahl groß liegt; `null` = noch nichts angetippt. */
  const [chosen, setChosen] = useState<number | null>(null)
  const wanted = useDebounced(query.trim(), 200)
  const note = isNote(query)
  useEffect(() => {
    if (!searching || !wanted || isNote(wanted)) {
      setResults(null)
      return
    }
    let live = true
    api.search(wanted).then((r) => live && setResults(r), () => live && setResults(null))
    return () => {
      live = false
    }
  }, [api, searching, wanted])
  const [codeHits, setCodeHits] = useState<CodeHit[]>([])
  useEffect(() => {
    if (!searching || wanted.length < 3 || /\s/.test(wanted) || isNote(wanted)) {
      setCodeHits([])
      return
    }
    let live = true
    // Ohne Code-Graph oder ohne Recht darauf fehlen nur diese Treffer.
    api.symbols(wanted.replace(/\(\)?$/, '')).then((h) => live && setCodeHits(h), () => live && setCodeHits([]))
    return () => {
      live = false
    }
  }, [api, searching, wanted])
  const { suggest, pending } = useSuggest(api, pick ? (pick.draft ?? pick.title) : searching ? query : '')
  useEffect(() => {
    const input = inputEl.current
    if (typing && input) {
      input.focus()
      // Der erste Buchstabe kann schon dastehen; weiter geht es dahinter.
      input.setSelectionRange(input.value.length, input.value.length)
    } else if (!typing) setQuery('')
    setFilter('')
    setChosen(null)
  }, [typing, pick])

  const saving = useSaving({ api, fields, route, notice, setNotice, open: navigate, finish, onChanged: () => onChanged?.() })
  /** Das Getippte wird ein Eintrag: ein Satz, oder ein Wort ohne Treffer. */
  const drafting = searching && !!query.trim() && (note || (!!results && !results.groups.length && !codeHits.length))
  const inField = !!results?.groups.some((g) => g.field)
  // Code zeigt sich, wenn die Eingabe danach aussieht, genau so heißt oder sonst nichts zu finden ist.
  const showsCode = codeHits.length > 0 && (looksLikeCode(wanted) || !results?.groups.length || codeHits[0].name.toLowerCase() === wanted.toLowerCase())
  const groups = useMemo(() => {
    const list: TypingGroup[] = []
    if (!searching || note || !query.trim()) return list
    const most = compact ? 1 : 3
    const loose = results?.groups.find((g) => g.field === null)
    if (loose) {
      const items = loose.hits.slice(0, most).map((h) => ({ label: h.title, route: { ...START, loose: true, entry: { kind: h.kind, id: h.id } } }))
      const rest = loose.total - items.length
      list.push({ label: text('suche.loose'), code: false, items, more: rest > 0 ? { label: text('suche.more', { count: rest }), route: { ...START, loose: true } } : null })
    }
    if (showsCode) {
      const items = codeHits.slice(0, most).map((h) => ({ label: h.name, route: { ...START, code: { graph: h.graph, key: h.key } } }))
      const rest = codeHits.length - items.length
      list.push({ label: text('suche.code'), code: true, items, more: rest > 0 ? { label: text('suche.more', { count: rest }), route: { ...START, code: { query: wanted } } } : null })
    }
    return list
  }, [searching, note, query, compact, results, showsCode, codeHits, wanted])
  const targetTexts = useMemo(() => ({ here: text('ziel.here'), fresh: (topic: string) => text('ziel.fresh', { topic }) }), [])
  const suggestedField = fields.findIndex((f) => f.id === suggest?.suggestion?.field)
  const targets = useMemo(() => {
    if (pick) {
      const own = fields.findIndex((f) => f.id === pick.field)
      return pickTargets(fields, pick, filter, chosen ?? (own >= 0 ? own : suggestedField), suggest, compact, targetTexts)
    }
    return drafting ? draftTargets(fields, suggest, parts, targetTexts) : null
  }, [pick, fields, filter, chosen, suggestedField, suggest, compact, drafting, parts, targetTexts])

  // Schneller als der Vorschlag: Dann entscheidet der Server beim Speichern.
  const asks = !(pending && !suggest && ui.filing.mode === 'auto') && mustAsk(ui.filing.mode, suggest?.suggestion ?? null)
  const aimed = searching ? (suggest?.suggestion ?? null) : null
  const toPick = (field: string | null) =>
    navigate({ ...START, pick: { title: splitNote(query).title ?? query.trim().split('\n')[0], draft: query, items: [], here: [], field } })
  const submit = () => {
    if (pick) {
      if (targets?.aim) void saving.choose(pick, targets.aim.target)
      return
    }
    if (!query.trim()) return
    if (asks) toPick(null)
    else void saving.save(query)
  }
  const onEnter = (force: boolean) => {
    const best = results?.best
    if (searching && !drafting && !force && showsCode && (looksLikeCode(wanted) || !best)) {
      navigate({ ...START, code: { graph: codeHits[0].graph, key: codeHits[0].key } })
    } else if (searching && !drafting && !force && best) {
      navigate({ field: best.placement?.field ?? null, topic: null, entry: { kind: best.kind, id: best.id }, loose: !best.placement })
    } else submit()
  }

  const wordy = drafting || compact
  const main: Pill | null = pick
    ? targets?.aim
      ? {
          label: targets.aim.fresh ? text(compact ? 'ziel.new_in_phone' : 'ziel.new_in', { field: targets.aim.label }) : targets.aim.label,
          color: tone(fields[targets.aim.field], dark),
          ink: ink(fields[targets.aim.field], dark),
          onTap: submit,
        }
      : pick.draft !== null && !filter.trim() && asks
        ? { label: text('ziel.later'), onTap: () => void saving.save(pick.draft!) }
        : null
    : !query.trim()
      ? null
      : {
          label: saving.busy
            ? text('suche.saving')
            : wordy && asks
              ? text('suche.save_ask')
              : wordy && aimed
                ? text('suche.save_in', { topic: aimed.topic?.name ?? fields[suggestedField]?.name ?? '' })
                : text('suche.save'),
          color: suggestedField >= 0 ? tone(fields[suggestedField], dark) : undefined,
          ink: suggestedField >= 0 ? ink(fields[suggestedField], dark) : undefined,
          onTap: submit,
        }
  const tools: Tool[] = [
    { label: text('suche.code'), icon: 'code', onTap: () => goTo('code') },
    { label: text('papierkorb.title'), icon: 'trash', onTap: () => goTo('papierkorb') },
    { label: text('suche.settings'), icon: 'settings', onTap: () => goTo('einstellungen') },
  ]
  const side: Pill | null = pick
    ? { label: text('ziel.cancel'), onTap: () => history.back() }
    : query.trim() && !asks && wordy
      ? { label: text('suche.elsewhere'), onTap: () => toPick(aimed?.field ?? null) }
      : null
  const question = pick && (pick.items.length > 1 ? text('ziel.ask_many', { count: pick.items.length }) : text('ziel.ask', { title: '\u0000' }).split('\u0000'))
  const line =
    saving.error ??
    (Array.isArray(question) ? (
      <>
        {question[0]}
        <b>{pick!.title}</b>
        {question[1]}
      </>
    ) : (
      question
    ))
  const value = pick ? filter : query
  const bar = barSize(
    { value, buttons: [side?.label, main?.label].filter((l) => l !== undefined), line: !!line, picking: !!pick, groups: groups.length },
    { width: size.width, height: visible },
    compact,
    scale,
    measure,
  )

  const typed = useMemo<Typing>(() => {
    const share = (f: Field) => results?.groups.find((g) => g.field === f.id)?.share ?? 0
    const found = inField
    const weights = targets?.weights ?? (found ? fields.map((f) => (share(f) ? 0.14 + 0.72 * share(f) : 0.045)) : parts)
    const lead = targets?.lead ?? (found ? weights.indexOf(Math.max(...weights)) : -1)
    return {
      bar: { w: bar.w, h: bar.h, lines: bar.lines },
      weights,
      lead,
      results: found ? results : null,
      targets,
      groups,
      fan: compact && lead >= 0 && !!targets && (!pick || !filter.trim() || !!targets.aim?.fresh),
    }
  }, [bar.w, bar.h, bar.lines, results, inField, targets, groups, fields, parts, compact, pick, filter])

  const unassigned = data.unassigned.entries
  /** Feld im Fächer unter dem Zeiger (Fensterkoordinaten), für das Ziehen zum Verschieben. */
  const fieldAtPoint = (x: number, y: number): string | null => {
    if (mode.kind !== 'open' || !current.current || !stage.current) return null
    const rect = stage.current.getBoundingClientRect()
    // Alles außerhalb des offenen Keils gehört zum Fächer.
    const i = fieldAt(current.current.frame, [x - rect.left, y - rect.top])
    return i === mode.index ? null : (fields[i]?.id ?? null)
  }
  const hint = unassigned > 0 ? text('kern.unassigned', { count: unassigned }) : ''
  /** Namen und Text für einen Zustand. Die Lage hängt nicht vom Zeiger ab, darum wächst nur die Fläche. */
  const sceneInput = useMemo<SceneInput>(
    () => ({
      fields,
      size,
      visible,
      measure,
      compact,
      scale,
      textScale: (scale * ui.fonts.size) / 18,
      parts,
      side: ui.side,
      typing: typed,
      freshText: (count) => text('kern.new_count', { count }),
      hint,
      heading: !route.topic && !route.entry,
    }),
    [fields, size, visible, measure, compact, scale, ui.fonts.size, parts, ui.side, typed, hint, route.topic, route.entry],
  )
  const sceneFor = useCallback((m: Mode): Scene => buildScene(m, sceneInput), [sceneInput])
  /** Startseite mit gewachsenem Feld unter dem Zeiger. */
  const startWith = useCallback(
    (hovered: number) => startFrame(hovered >= 0 ? grown(parts, hovered, ui.motion.grow.amount) : parts, size, ui.side),
    [parts, size, ui.side, ui.motion.grow.amount],
  )

  // ---------- Zeichnen ----------

  const current = useRef<{ frame: Frame; names: Box[]; box: Bar } | null>(null)
  const raf = useRef(0)
  const animating = useRef(false)

  const paint = useCallback(
    (frame: Frame, names: Box[], m: Mode, b: Bar = circle(frame)) => {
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
      if (m.kind === 'page' && pageEl.current) {
        const from = frame.bounds[fields.length]
        const rest = biggest(cutouts(frame.dot, size, from, Math.max(from, frame.bounds[0] + Math.PI * 2)))
        pageEl.current.style.clipPath = `polygon(${rest ? rest.map((q) => `${q[0].toFixed(1)}px ${q[1].toFixed(1)}px`).join(',') : '0 0'})`
      }
      if ((m.kind === 'open' || m.kind === 'page') && pageEl.current) {
        const [near, far] = m.kind === 'open' ? [frame.bounds[m.index], frame.bounds[m.index + 1]] : [frame.bounds[fields.length], frame.bounds[0]]
        const [from, to] = (compact ? [14, 60] : [24, 88]).map((v) => v * scale)
        pageEl.current.style.maskImage = [near, far].map((bound) => fade(frame.dot, bound, size, from, to)).join(',')
      }
      names.forEach((b, i) => {
        const el = nameEls.current[i]
        if (!el) return
        el.style.fontSize = `${b.fs.toFixed(2)}px`
        el.style.transform = `translate(${b.x.toFixed(1)}px,${b.y.toFixed(1)}px)`
        // Der Name des offenen Felds steht als Überschrift auf der Seite, sobald sie da ist.
        const o = m.kind === 'open' && i === m.index && pageEl.current?.dataset.da ? 0 : b.o
        el.style.opacity = String(o)
        el.style.pointerEvents = o > 0.5 ? 'auto' : 'none'
      })
      const dot = dotEl.current
      if (dot) {
        dot.style.width = `${b.w.toFixed(1)}px`
        dot.style.height = `${b.h.toFixed(1)}px`
        dot.style.borderRadius = `${b.r.toFixed(1)}px`
        dot.style.transform = `translate(${(b.x - b.w / 2).toFixed(1)}px,${(b.y - b.h / 2).toFixed(1)}px)`
        const bar = barEl.current
        if (bar) {
          bar.style.borderRadius = dot.style.borderRadius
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
      current.current = { frame, names, box: b }
    },
    [size, fields, dark, compact, scale],
  )

  const showLines = useCallback(({ rows }: Scene, visible: boolean) => {
    lineEls.current.forEach((el, i) => {
      if (!el) return
      el.classList.toggle('da', visible)
      // Beim Ausblenden bleibt der alte Text stehen, bis er weg ist.
      if (!visible) return
      const width = el.clientWidth
      el.replaceChildren(...(rows[i] ?? []).map((r) => rowNode(r, width)))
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
  /** Nach dem Ziehen geht die nächste Bewegung schneller: Faktor auf ihre Dauer. */
  const pace = useRef(1)
  const lastKey = useRef('')

  /** Fährt von der gezeigten Lage zu `scene`. Text erscheint, wenn die Felder zu 93 % am Ziel sind. */
  const go = useCallback(
    (scene: Scene, m: Mode, kind: 'open' | 'close' | 'release' | 'grow' | 'morph', lines: boolean, stays = -1) => {
      cancelAnimationFrame(raf.current)
      const from = current.current ?? { frame: scene.frame, names: scene.names, box: scene.box }
      const motion = motionFor(kind)
      motion.duration *= current.current ? pace.current : 0
      pace.current = 1
      const page = m.kind === 'open' || m.kind === 'page'
      if (kind === 'open') delete pageEl.current?.dataset.da
      const to = nearest(from.frame, scene.frame)
      const toBox = m.kind === 'search' || m.kind === 'pick' ? scene.box : circle(to)
      const wait = settledAt(motion.curve)
      sceneRef.current = scene
      animating.current = motion.duration > 0
      if (lines) showLines(scene, false)
      if (kind === 'grow') showLines(scene, true)
      const begin = performance.now()
      let shown = kind === 'grow'
      const step = (now: number) => {
        const progress = motion.duration ? Math.min(1, (now - begin) / motion.duration) : 1
        const t = ease(motion.curve, progress)
        const frame = interpolate(from.frame, to, t, size)
        const names = scene.names.map((b, i) => travel(from.names[i] ?? b, b, t, progress, Math.hypot(size.width, size.height) * 0.16, i === stays))
        const mix = (k: keyof Bar) => lerp(from.box[k], toBox[k], t)
        const box: Bar = { x: mix('x'), y: mix('y'), w: mix('w'), h: mix('h'), r: mix('r') }
        if (progress === 1 && page && pageEl.current) pageEl.current.dataset.da = 'true'
        paint(progress === 1 ? to : frame, progress === 1 ? scene.names : names, m, progress === 1 ? toBox : box)
        if (!shown && lines && progress >= wait) {
          shown = true
          showLines(scene, true)
        }
        if (progress < 1) raf.current = requestAnimationFrame(step)
        else {
          animating.current = false
          if (lines) showLines(scene, true)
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
    const key = `${hint}|${size.width}x${size.height}|${dark}|${evening}|${fields.map((f) => `${f.id}${f.name}${f.new_entries}${f.usage}${f.newest.map((n) => n.id).join()}`).join()}|${ui.side}|${heading.family}`
    const modeChanged = modeRef.current !== mode
    const last = modeRef.current
    const before = last.kind
    modeRef.current = mode
    // Das geöffnete oder gerade verlassene Feld: Sein Name wandert auch über weite Wege.
    const stays = mode.kind === 'open' ? mode.index : last.kind === 'open' ? last.index : -1
    const scene = sceneFor(mode)
    if (modeChanged && current.current) go(scene, mode, mode.kind === 'open' || mode.kind === 'page' ? 'open' : mode.kind !== 'start' || (before !== 'open' && before !== 'page') ? 'morph' : 'close', true, stays)
    else if (key !== lastKey.current || !current.current) {
      go(scene, mode, 'release', false)
      showLines(scene, true)
    }
    lastKey.current = key
    // Ohne Hover und Ziehen: die gehören nicht zum Zustand.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, fontsReady, size, dark, evening, fields, hint, ui.side, heading.family])

  // Neue Treffer oder Ziele: Felder wachsen oder schrumpfen. Wächst nur die Leiste, bleibt der Text stehen.
  // Auch die Bildschirmtastatur ändert den Platz.
  const shown = useRef<Typing | null>(null)
  const room = useRef(visible)
  useLayoutEffect(() => {
    const before = shown.current
    if (before === typed && room.current === visible) return
    shown.current = typed
    const same = room.current === visible && before && before.targets === typed.targets && before.results === typed.results && before.groups.length === typed.groups.length && before.fan === typed.fan
    room.current = visible
    if ((mode.kind !== 'search' && mode.kind !== 'pick') || !current.current || !fontsReady) return
    const scene = sceneFor(mode)
    go(scene, mode, 'morph', !same)
    if (same) showLines(scene, true)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [typed, visible])

  useEffect(() => () => cancelAnimationFrame(raf.current), [])

  // ---------- Zeiger ----------

  const growTo = useCallback(
    (index: number) => {
      if (mode.kind !== 'start' || !sceneRef.current) return
      const base = sceneRef.current
      const frame = startWith(index)
      go({ ...base, frame }, mode, 'grow', false)
    },
    [mode, startWith, go],
  )

  const drag = useRef<{
    id: number
    from: Point
    offset: Point
    base: Frame
    /** Aus einem offenen Feld: die Startseite, der man sich beim Ziehen nähert. */
    home: Frame | null
    /** Wie weit man ihr schon ist, 0 bis 1. */
    near: number
    /** `null`, bis der Finger sich bewegt hat. */
    to: Point | null
    last: Point | null
    movedAt: number
    textAt: number
    scene: Scene | null
  } | null>(null)

  const pointOf = (e: { clientX: number; clientY: number }): Point => {
    const r = stage.current!.getBoundingClientRect()
    return [e.clientX - r.left, e.clientY - r.top]
  }

  const onDotDown = (e: React.PointerEvent) => {
    if ((mode.kind !== 'start' && mode.kind !== 'open') || !current.current) return
    e.currentTarget.setPointerCapture(e.pointerId)
    const base = current.current.frame
    const p = pointOf(e)
    drag.current = {
      id: e.pointerId,
      from: p,
      offset: [base.dot[0] - p[0], base.dot[1] - p[1]],
      base,
      home: mode.kind === 'open' ? nearest(base, startFrame(parts, size, ui.side)) : null,
      near: 0,
      to: null,
      last: null,
      movedAt: 0,
      textAt: 0,
      scene: null,
    }
    if (mode.kind === 'start') cancelAnimationFrame(raf.current)
  }

  const onDotMove = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d || d.id !== e.pointerId) return
    const p = pointOf(e)
    if (!d.to && Math.hypot(p[0] - d.from[0], p[1] - d.from[1]) < 6) return
    const first = !d.to
    d.to = [p[0] + d.offset[0], p[1] + d.offset[1]]
    if (!first) return
    setDragging(true)
    cancelAnimationFrame(raf.current)
    raf.current = requestAnimationFrame(follow)
  }

  /** Läuft, solange gezogen wird: Die Namen folgen weich, Text erscheint, sobald der Finger ruht. */
  const follow = (now: number) => {
    const d = drag.current
    if (!d?.to || !current.current) return
    const { base, home } = d
    let frame = dragFrame(base, d.to, size)
    if (home) {
      d.near = Math.min(1, Math.max(0, (base.dot[1] - frame.dot[1]) / Math.max(1, Math.abs(base.dot[1] - home.dot[1]))))
      frame = { ...frame, bounds: base.bounds.map((b, i) => lerp(b, home.bounds[i], d.near)) }
    }
    if (!d.last || Math.hypot(frame.dot[0] - d.last[0], frame.dot[1] - d.last[1]) > 0.5) {
      d.last = frame.dot
      d.movedAt = now
      d.textAt = 0
      d.scene = dragScene(frame, sceneInput, true)
      showLines(d.scene, false)
    } else if (!d.textAt && now - d.movedAt > 130) {
      d.textAt = now + 170
      d.scene = dragScene(frame, sceneInput, false)
      showLines(d.scene, false)
    } else if (d.textAt && now > d.textAt) {
      d.textAt = Infinity
      showLines(d.scene!, true)
    }
    const goal = d.scene!.names
    const names = current.current.names.map((a, i) => {
      const b = goal[i]
      const t = d.textAt === Infinity ? 1 : 0.34
      return a.o ? { x: lerp(a.x, b.x, t), y: lerp(a.y, b.y, t), fs: Math.max(1, lerp(a.fs, b.fs, t)), o: lerp(a.o, b.o, t) } : { ...b, o: b.o * t }
    })
    paint(frame, names, { kind: 'start' })
    raf.current = requestAnimationFrame(follow)
  }

  const onDotUp = (e: React.PointerEvent) => {
    const d = drag.current
    if (!d || d.id !== e.pointerId) return
    drag.current = null
    // Nur angetippt: Das übernimmt der Klick.
    if (!d.to) return
    // Der Klick nach dem Ziehen zählt nicht als Tippen.
    suppressClick.current = true
    setTimeout(() => (suppressClick.current = false), 0)
    cancelAnimationFrame(raf.current)
    setDragging(false)
    if (!current.current) return
    if (d.home) {
      if (d.near > 0.28) {
        pace.current = 460 / 640
        return navigate(START)
      }
      pace.current = 380 / 640
      return go(sceneFor(mode), mode, 'open', true, mode.kind === 'open' ? mode.index : -1)
    }
    const shares = areaShares(current.current.frame, size)
    const best = shares.indexOf(Math.max(...shares))
    if (shares[best] < OPEN_SHARE) return go(sceneFor(mode), mode, 'release', true)
    pace.current = 520 / 640
    navigate({ field: fields[best].id, topic: null, entry: null })
  }

  const suppressClick = useRef(false)

  const openField = (index: number) => navigate({ field: fields[index].id, topic: null, entry: null })

  useEffect(() => {
    const back = () => {
      if (landing.current) {
        const next = landing.current
        landing.current = null
        history.replaceState({ neu: next }, '', location.href)
        setRoute(next)
        return
      }
      const now = (history.state as { neu?: Route } | null)?.neu ?? START
      setNotice(null)
      setRoute(now)
      if (now.search) setQuery(now.query ?? '')
    }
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

  /** Antippen eines Felds: öffnet es, bei der Zielwahl klappt es seine Themen auf. */
  const tapField = (index: number) => {
    if (mode.kind === 'pick') {
      if (index === typed.lead) return
      setChosen(index)
      if (!targets?.aim?.fresh) setFilter('')
      inputEl.current?.focus()
    } else if (mode.kind === 'search' && drafting) {
      if (index !== typed.lead) toPick(fields[index].id)
    } else if (mode.kind !== 'open' || index !== mode.index) openField(index)
  }

  const run = async (act: Act, index: number, el: HTMLElement) => {
    if ('copy' in act) {
      if (el.dataset.done || !(await copyText(act.copy))) return
      // Der Befehl selbst meldet es, ohne dass sich die Zeile verschiebt.
      el.dataset.done = text('suche.copied')
      setTimeout(() => delete el.dataset.done, 900)
      return
    }
    if ('open' in act) navigate({ field: fields[index].id, topic: null, entry: act.open })
    else if ('topic' in act) navigate({ field: fields[index].id, topic: act.topic, entry: null })
    else if ('target' in act && !saving.busy) void (pick ? saving.choose(pick, act.target) : saving.save(query, act.target))
  }

  const onStageClick = (e: React.MouseEvent) => {
    if (suppressClick.current || !current.current) return
    const hit = e.target as HTMLElement
    const act = hit.closest<HTMLElement>('[data-act]')
    if (act) return void run(JSON.parse(act.dataset.act!) as Act, Number(act.closest<HTMLElement>('.fluss')!.dataset.field), act)
    if (hit.closest('button, a, .seite, form')) return
    tapField(fieldAt(current.current.frame, pointOf(e)))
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
  /** Ein Pixel des Entwurfs auf den Seiten: Fenstergröße mal Textgröße. */
  const unit = { '--u': `${((scale * ui.fonts.size) / 18).toFixed(4)}px` } as CSSProperties

  return (
    <main
      ref={stage}
      className={`buehne${dragging ? ' zieht' : ''}${open || paged ? ' offen' : ''}${paged ? (route.code ? ' grund' : ' auf-punkt') : ''}${typing ? ' suchen' : ''}`}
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
            <button type="button" onClick={() => tapField(i)}>
              {f.name}
            </button>
          </h2>
          <div ref={(el) => void (lineEls.current[i] = el)} className="fluss" data-field={i} />
        </div>
      ))}
      {open && (
        <section ref={pageEl} className="seite" style={{ color: ink(open, dark), ...unit }} aria-label={open.name}>
          <OffeneSeite
            field={open}
            fields={fields}
            route={route}
            go={navigate}
            size={size}
            compact={compact}
            scale={scale}
            onRead={() => onChanged?.()}
            notice={notice}
            actions={saving.actions}
            loose={saving.loose}
            busy={saving.busy}
            fieldAtPoint={fieldAtPoint}
          />
        </section>
      )}
      {paged && (
        <section ref={pageEl} className={`seite ${route.code ? 'grund' : 'auf-punkt'}`} style={unit} aria-label={text(route.code ? 'suche.code' : 'lose.title')}>
          {route.code ? (
            <Suspense fallback={null}>
              <Code code={route.code} go={navigate} />
            </Suspense>
          ) : route.entry ? (
            <OffeneSeite
              field={null}
              fields={fields}
              route={route}
              go={navigate}
              size={size}
              compact={compact}
              scale={scale}
              onRead={() => onChanged?.()}
              notice={notice}
              actions={saving.actions}
              loose={saving.loose}
              busy={saving.busy}
            />
          ) : (
            <Lose fields={fields} count={unassigned} go={navigate} notice={notice} actions={saving.actions} loose={saving.loose} busy={saving.busy} />
          )}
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
        onClick={() => {
          if (!suppressClick.current && !typing) navigate({ field: null, topic: null, entry: null, search: true })
        }}
        tabIndex={typing ? -1 : 0}
      >
        <span className="strich" aria-hidden="true" />
      </button>
      {typing && (
        <Leiste
          form={barEl}
          input={inputEl}
          value={value}
          lines={bar.lines}
          scale={scale}
          placeholder={text(pick ? (compact ? 'ziel.placeholder_phone' : 'ziel.placeholder') : compact ? (query.trim() ? 'suche.placeholder_phone' : 'suche.placeholder_tools') : 'suche.placeholder')}
          label={text(pick ? 'ziel.label' : 'suche.label')}
          line={line}
          stacked={compact && !!value && !pick}
          side={side}
          main={main}
          tools={pick ? [] : tools}
          busy={saving.busy}
          groups={groups}
          onOpen={navigate}
          onChange={(next) => {
            saving.clearError()
            if (pick) setFilter(next)
            else setQuery(next)
          }}
          onEnter={onEnter}
        />
      )}
      {hint && !open && !typing && !paged && (
        <button ref={hintEl} type="button" className="hinweis" hidden={dragging} onClick={() => navigate({ ...START, loose: true })}>
          {hint}
        </button>
      )}
    </main>
  )
}
