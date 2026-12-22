// Ziehen zum Verschieben: Maus nach einem kleinen Stück, Finger nach kurzem Gedrückthalten (mit Vibration, wo möglich).
// Ersetzt keine Knöpfe: Alles geht auch mit „Verschieben“ und der Tastatur.
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode } from 'react'
import type { EntrySummary, Field, Topic } from '../api-typen.ts'

/** Was gezogen wird. */
export type Fracht =
  | { kind: 'entries'; items: EntrySummary[]; label: string }
  | { kind: 'topic'; topic: Topic; label: string }

/** Worauf es fällt: ein Thema in diesem Feld oder ein anderes Feld im Fächer. */
export type Ziel = { kind: 'topic'; topic: Topic } | { kind: 'field'; field: Field }

const HOLD_MS = 450
const MOVE_PX = 6
/** Beim Halten mit dem Finger darf er nicht wandern, sonst ist es ein Blättern. */
const SLIP_PX = 10

interface Options {
  /** Ziel unter dem Zeiger (Fensterkoordinaten). */
  at: (x: number, y: number) => Ziel | null
  onDrop: (fracht: Fracht, ziel: Ziel) => void
  /** Text für das Ziel, wie „nach Reisen“. */
  describe: (ziel: Ziel) => string
}

interface Live {
  fracht: Fracht
  x: number
  y: number
  ziel: Ziel | null
}

export function useZiehen({ at, onDrop, describe }: Options) {
  const [live, setLive] = useState<Live | null>(null)
  const state = useRef<{ fracht: Fracht; from: [number, number]; touch: boolean; id: number; timer: number; on: boolean } | null>(null)
  const fresh = useRef({ at, onDrop })
  useEffect(() => {
    fresh.current = { at, onDrop }
  })
  /** Ein Klick direkt nach dem Ziehen zählt nicht. */
  const dragged = useRef(false)
  const cleanup = useRef<() => void>(() => {})

  useEffect(() => () => cleanup.current(), [])

  const begin = (e: ReactPointerEvent, fracht: Fracht) => {
    if (e.button !== 0 || state.current) return
    const touch = e.pointerType !== 'mouse'
    const s = { fracht, from: [e.clientX, e.clientY] as [number, number], touch, id: e.pointerId, timer: 0, on: false }
    state.current = s

    const start = () => {
      s.on = true
      navigator.vibrate?.(20)
      document.documentElement.style.userSelect = 'none'
      setLive({ fracht, x: s.from[0], y: s.from[1], ziel: fresh.current.at(s.from[0], s.from[1]) })
    }
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== s.id) return
      const far = Math.hypot(ev.clientX - s.from[0], ev.clientY - s.from[1])
      if (!s.on) {
        if (s.touch) {
          if (far > SLIP_PX) stop()
        } else if (far > MOVE_PX) start()
        return
      }
      setLive({ fracht, x: ev.clientX, y: ev.clientY, ziel: fresh.current.at(ev.clientX, ev.clientY) })
    }
    const up = (ev: PointerEvent) => {
      if (ev.pointerId !== s.id) return
      const hit = s.on ? fresh.current.at(ev.clientX, ev.clientY) : null
      const was = s.on
      stop()
      if (was) {
        dragged.current = true
        setTimeout(() => (dragged.current = false), 0)
        if (hit) fresh.current.onDrop(fracht, hit)
      }
    }
    const cancel = (ev: PointerEvent) => ev.pointerId === s.id && stop()
    const key = (ev: KeyboardEvent) => {
      if (ev.key === 'Escape' && s.on) {
        ev.stopPropagation()
        stop()
      }
    }
    // Läuft das Ziehen, soll der Finger nicht blättern.
    const block = (ev: TouchEvent) => s.on && ev.cancelable && ev.preventDefault()
    const menu = (ev: Event) => (s.touch ? ev.preventDefault() : undefined)

    const stop = () => {
      clearTimeout(s.timer)
      removeEventListener('pointermove', move)
      removeEventListener('pointerup', up)
      removeEventListener('pointercancel', cancel)
      removeEventListener('keydown', key, true)
      removeEventListener('touchmove', block)
      removeEventListener('contextmenu', menu)
      document.documentElement.style.userSelect = ''
      state.current = null
      setLive(null)
      cleanup.current = () => {}
    }
    cleanup.current = () => stop()
    addEventListener('pointermove', move)
    addEventListener('pointerup', up)
    addEventListener('pointercancel', cancel)
    addEventListener('keydown', key, true)
    addEventListener('touchmove', block, { passive: false })
    addEventListener('contextmenu', menu)
    if (touch) s.timer = window.setTimeout(start, HOLD_MS)
  }

  const ghost: ReactNode = live && (
    <div className="ghost" aria-hidden="true" style={{ transform: `translate(${live.x + 14}px, ${live.y + 14}px)` }}>
      <b>{live.fracht.label}</b>
      {live.ziel && <span>{describe(live.ziel)}</span>}
    </div>
  )

  return { begin, ghost, active: !!live, over: live?.ziel ?? null, wasDragged: () => dragged.current }
}
