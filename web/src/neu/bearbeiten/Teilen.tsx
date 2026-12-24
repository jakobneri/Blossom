// Eintrag in ein Team übertragen: kopieren oder verschieben. Nur der Nutzer, nie ein Agent.
import { useEffect, useState } from 'react'
import type { EntryDetail } from '../api-typen.ts'
import { errorText } from '../kern/api.ts'
import Symbol from '../kern/Symbol.tsx'
import { personalWorkspace } from '../einstellungen/netz.ts'
import { shareEntry, teamsWithPolicy, type TeamRef } from '../einstellungen/team-netz.ts'
import { text } from '../texte/index.ts'

export default function Teilen({ entry, onMoved }: { entry: EntryDetail; onMoved: () => void }) {
  const [teams, setTeams] = useState<TeamRef[]>([])
  const [from, setFrom] = useState<string | null>(null)
  const [open, setOpen] = useState(false)
  const [target, setTarget] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null)

  useEffect(() => {
    let active = true
    Promise.all([teamsWithPolicy(), personalWorkspace()]).then(
      ([t, p]) => {
        if (!active) return
        setTeams(t)
        setFrom(p)
        setTarget(t[0]?.id ?? '')
      },
      () => undefined, // ohne Teams kein Knopf
    )
    return () => {
      active = false
    }
  }, [])
  if (!teams.length || !from) return null

  const run = async (mode: 'copy' | 'move') => {
    setBusy(true)
    setMessage(null)
    try {
      await shareEntry(from, { to: target, kind: entry.kind, id: entry.id, mode })
      const name = teams.find((t) => t.id === target)?.name ?? ''
      if (mode === 'move') return onMoved()
      setMessage({ ok: true, text: text('einladung.share.done', { team: name }) })
    } catch (e) {
      setMessage({ ok: false, text: errorText(text('einladung.share.failed'), e) })
    }
    setBusy(false)
  }

  return (
    <>
      <button type="button" aria-expanded={open} aria-label={text('einladung.share.button')} title={text('einladung.share.title')} onClick={() => setOpen(!open)}>
        <span className="wort">{text('einladung.share.button')}</span>
        <Symbol name="share" />
      </button>
      {open && (
        <div className="teilen" role="group" aria-label={text('einladung.share.title')}>
          <select value={target} aria-label={text('einladung.share.title')} onChange={(e) => setTarget(e.target.value)}>
            {teams.map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}
          </select>
          <div className="knoepfe">
            <button type="button" disabled={busy || !target} onClick={() => void run('copy')}>{text('einladung.share.copy')}</button>
            <button type="button" disabled={busy || !target} onClick={() => void run('move')}>{text('einladung.share.move')}</button>
            <button type="button" onClick={() => setOpen(false)}>{text('einladung.share.close')}</button>
          </div>
          <p className="leise">{text('einladung.share.hint')}</p>
          {message && <p role={message.ok ? 'status' : 'alert'}>{message.text}</p>}
        </div>
      )}
    </>
  )
}
