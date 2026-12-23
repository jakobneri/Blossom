// Hält `--tastatur` auf der Höhe, die eine Bildschirmtastatur vom unteren Rand verdeckt,
// damit feste Leisten unten darüber stehen bleiben.
import { useEffect } from 'react'

export function useKeyboardInset(): void {
  useEffect(() => {
    const view = window.visualViewport
    if (!view) return
    const root = document.documentElement
    const read = () => {
      // Wer hineinzoomt, verkleinert den Ausschnitt ebenfalls; das ist keine Tastatur.
      const covered = view.scale <= 1.01 ? Math.max(0, window.innerHeight - view.offsetTop - view.height) : 0
      root.style.setProperty('--tastatur', `${Math.round(covered)}px`)
    }
    read()
    view.addEventListener('resize', read)
    view.addEventListener('scroll', read)
    return () => {
      view.removeEventListener('resize', read)
      view.removeEventListener('scroll', read)
      root.style.removeProperty('--tastatur')
    }
  }, [])
}
