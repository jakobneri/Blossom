// Eintrag in ein Team übertragen: kopieren oder verschieben. Nur der Nutzer, nie ein Agent.
import { useEffect, useState } from 'react'
import type { EntryDetail } from '../api-typen.ts'
import { errorText } from '../kern/api.ts'
import Symbol from '../kern/Symbol.tsx'
import { personalWorkspace } from '../einstellungen/netz.ts'
import { shareEntry, teamsWithPolicy, type TeamRef } from '../einstellungen/team-netz.ts'
import { text } from '../texte/index.ts'

interface Ziele {
  teams: TeamRef[]
  from: string | null
}
let cache: Promise<Ziele> | null = null
/** Teams und der persönliche Bereich, einmal je Seite geladen; ohne Teams kein Knopf. */
function useZiele(): Ziele | null {
  const [z, setZ] = useState<Ziele | null>(null)
  useEffect(() => {
    let active = true
    cache ??= Promise.all([teamsWithPolicy(), personalWorkspace()]).then(([teams, from]) => ({ teams, from }))
    cache.then(
      (v) => active && setZ(v),
      () => {
        cache = null
      },
    )
    return () => {
      active = false
    }
  }, [])
  return z && z.teams.length && z.from ? z : null
}

/** Das Symbol oben am Eintrag; das Feld darunter ist `TeilenFeld`. */
export function TeilenKnopf({ open, onToggle }: { open: boolean; onToggle: () => void }) {
  if (!useZiele()) return null
  return (
    <button type="button" aria-expanded={open} aria-label={text('einladung.share.button')} title={text('einladung.share.title')} onClick={onToggle}>
      <span className="wort">{text('einladung.share.button')}</span>
      <Symbol name="share" />
    </button>
  )
}

export function TeilenFeld({ entry, onMoved, onClose }: { entry: EntryDetail; onMoved: () => void; onClose: () => void }) {
  const ziele = useZiele()
  const [target, setTarget] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null)
  if (!ziele || !ziele.from) return null
  const { teams, from } = ziele
  const chosen = target || teams[0].id

  const run = async (mode: 'copy' | 'move') => {
    setBusy(true)
    setMessage(null)
    try {
      await shareEntry(from, { to: chosen, kind: entry.kind, id: entry.id, mode })
      if (mode === 'move') return onMoved()
      setMessage({ ok: true, text: text('einladung.share.done', { team: teams.find((t) => t.id === chosen)?.name ?? '' }) })
    } catch (e) {
      setMessage({ ok: false, text: errorText(text('einladung.share.failed'), e) })
    }
    setBusy(false)
  }

  return (
    <div className="teilen" role="group" aria-label={text('einladung.share.title')}>
      <select value={chosen} aria-label={text('einladung.share.title')} onChange={(e) => setTarget(e.target.value)}>
        {teams.map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}
      </select>
      <div className="knoepfe">
        <button type="button" disabled={busy} onClick={() => void run('copy')}>{text('einladung.share.copy')}</button>
        <button type="button" disabled={busy} onClick={() => void run('move')}>{text('einladung.share.move')}</button>
        <button type="button" onClick={onClose}>{text('einladung.share.close')}</button>
      </div>
      <p className="leise">{text('einladung.share.hint')}</p>
      {message && <p role={message.ok ? 'status' : 'alert'}>{message.text}</p>}
    </div>
  )
}
