// Immer sichtbar oben rechts: führt zu den Threads und zeigt, wie viele Anfragen an meine Agenten warten.
import { useEffect, useState } from 'react'
import { navigate, usePath } from '../kern/router.ts'
import { text } from '../texte/index.ts'
import { threadQuelle } from './quelle.ts'
import './threads.css'

export default function ThreadsPille() {
  const pfad = usePath()
  const [anfragen, setAnfragen] = useState(0)
  // Nur beim Öffnen einer Seite fragen, nicht im Takt.
  useEffect(() => {
    let aktiv = true
    threadQuelle.anfragen().then(
      (l) => aktiv && setAnfragen(l.length),
      () => undefined,
    )
    return () => {
      aktiv = false
    }
  }, [pfad])
  if (pfad === 'threads' || pfad.startsWith('threads/')) return null
  return (
    <button type="button" className="th-pille" onClick={() => navigate('threads')}>
      {text('threads.pill')}
      {anfragen > 0 && <b>{anfragen}</b>}
    </button>
  )
}
