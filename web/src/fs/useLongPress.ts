import { useRef } from 'react'

/** Touch-Long-Press-Helfer (500 ms, mit Vibration falls verfügbar). */
export function useLongPress(onLongPress: (x: number, y: number) => void, delayMs = 500) {
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const start = useRef<{ x: number; y: number } | null>(null)
  const triggered = useRef(false)

  const clear = () => {
    clearTimeout(timer.current)
    timer.current = undefined
    start.current = null
  }

  return {
    onPointerDown: (e: React.PointerEvent) => {
      if (e.pointerType !== 'touch') return
      triggered.current = false
      const x = e.clientX
      const y = e.clientY
      start.current = { x, y }
      clearTimeout(timer.current)
      timer.current = setTimeout(() => {
        triggered.current = true
        if (typeof navigator !== 'undefined' && typeof navigator.vibrate === 'function') {
          navigator.vibrate(15)
        }
        onLongPress(x, y)
      }, delayMs)
    },
    onPointerMove: (e: React.PointerEvent) => {
      if (!start.current) return
      if (Math.hypot(e.clientX - start.current.x, e.clientY - start.current.y) > 8) {
        clear()
      }
    },
    onPointerUp: clear,
    onPointerCancel: clear,
    wasLongPress: () => {
      const v = triggered.current
      triggered.current = false
      return v
    },
  }
}
