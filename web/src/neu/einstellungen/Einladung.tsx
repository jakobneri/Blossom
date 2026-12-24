// Im Bereich „Team“: Einladungslink erzeugen, offene Einladungen widerrufen, Richtlinie für Agenten.
import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { errorText } from '../kern/api.ts'
import { currentLocale, text, type TextKey } from '../texte/index.ts'
import { createInvite, inviteUrl, listInvites, revokeInvite, setAgentWrite, type Invite, type NewInvite } from './team-netz.ts'

const ROLES: [Invite['role'], TextKey][] = [
  ['guest', 'einstellungen.team.role.guest'],
  ['member', 'einstellungen.team.role.member'],
  ['admin', 'einstellungen.team.role.admin'],
]
const DAYS = [1, 7, 14, 30]
const date = (ts: number) => new Date(ts).toLocaleDateString(currentLocale(), { day: 'numeric', month: 'long' })

export default function Einladung({ team, isOwner }: { team: string; isOwner: boolean }) {
  const [open, setOpen] = useState<Invite[] | null>(null)
  const [fresh, setFresh] = useState<NewInvite | null>(null)
  const [role, setRole] = useState<Invite['role']>('member')
  const [days, setDays] = useState(7)
  const [email, setEmail] = useState('')
  const [linked, setLinked] = useState(false)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)

  const load = useCallback(async () => {
    try {
      setOpen(await listInvites(team))
    } catch (e) {
      setProblem(errorText(text('kern.load'), e))
    }
  }, [team])
  useEffect(() => {
    void load()
  }, [load])

  const create = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setProblem(null)
    setCopied(false)
    try {
      setFresh(await createInvite(team, { role, days, linked, ...(email.trim() ? { email: email.trim() } : {}) }))
      setEmail('')
      await load()
    } catch (err) {
      setProblem(errorText(text('einladung.link.failed'), err))
    }
    setBusy(false)
  }
  const revoke = async (id: string) => {
    try {
      await revokeInvite(team, id)
      if (fresh?.id === id) setFresh(null)
      await load()
    } catch (err) {
      setProblem(errorText(text('einladung.revoke_failed'), err))
    }
  }
  const url = fresh ? inviteUrl(fresh.token) : ''
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(url)
      setCopied(true)
    } catch {
      /* Der Link steht im Feld und lässt sich dort markieren. */
    }
  }

  return (
    <div className="einladung">
      <h3>{text('einladung.link.title')}</h3>
      <p className="hint">{text('einladung.link.hint')}</p>
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      <form className="actions" onSubmit={create}>
        <select className="field-input slim" aria-label={text('einstellungen.team.role')} value={role} onChange={(e) => setRole(e.target.value as Invite['role'])}>
          {ROLES.filter(([r]) => r !== 'admin' || isOwner).map(([r, k]) => <option key={r} value={r}>{text(k)}</option>)}
        </select>
        <select className="field-input slim" aria-label={text('einladung.link.days')} value={days} onChange={(e) => setDays(Number(e.target.value))}>
          {DAYS.map((d) => <option key={d} value={d}>{text(d === 1 ? 'einladung.link.days_1' : 'einladung.link.days_n', { n: d })}</option>)}
        </select>
        <input className="field-input" type="email" placeholder={text('einladung.link.email')} aria-label={text('einladung.link.email')} value={email} onChange={(e) => setEmail(e.target.value)} />
        <label className="check">
          <input type="checkbox" checked={linked} onChange={(e) => setLinked(e.target.checked)} /> {text('einladung.link.linked')}
        </label>
        <button type="submit" className="link strong" disabled={busy}>{text(busy ? 'einladung.link.creating' : 'einladung.link.create')}</button>
      </form>
      {linked && <p className="hint">{text('einladung.link.linked_hint')}</p>}
      {fresh && (
        <div className="neuer-link">
          <p className="hint">{text('einladung.link.new')}</p>
          <div className="actions">
            <input className="field-input" readOnly value={url} aria-label={text('einladung.link.title')} onFocus={(e) => e.currentTarget.select()} />
            <button type="button" className="link strong" onClick={() => void copy()}>{text(copied ? 'einladung.link.copied' : 'einladung.link.copy')}</button>
          </div>
        </div>
      )}
      <h3>{text('einladung.open')}</h3>
      {open && open.length === 0 && <p className="quiet">{text('einladung.open.none')}</p>}
      <ul className="members">
        {(open ?? []).map((i) => (
          <li key={i.id}>
            {text('einladung.open.line', { role: text(ROLES.find(([r]) => r === i.role)?.[1] ?? 'einstellungen.team.role.member'), date: date(i.expires_at) })}
            {i.email && <span className="quiet"> {text('einladung.open.for', { email: i.email })}</span>}{' '}
            <button type="button" className="link" onClick={() => void revoke(i.id)}>{text('einladung.revoke')}</button>
          </li>
        ))}
      </ul>
    </div>
  )
}

/** Schalter „Agenten dürfen schreiben“ eines Teams (nur Administratoren und Inhaber). */
export function Richtlinie({ team, value }: { team: string; value: 'on' | 'off' }) {
  const [on, setOn] = useState(value === 'on')
  const [problem, setProblem] = useState<string | null>(null)
  const toggle = async () => {
    const next = !on
    setOn(next)
    try {
      await setAgentWrite(team, next ? 'on' : 'off')
      setProblem(null)
    } catch (e) {
      setOn(!next)
      setProblem(errorText(text('einladung.policy.failed'), e))
    }
  }
  return (
    <div className="richtlinie">
      <h3>{text('einladung.policy.title')}</h3>
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      <div className="choice">
        <button type="button" role="switch" aria-checked={on} onClick={() => void toggle()}>{text('einladung.policy.write')}</button>
      </div>
      <p className="hint">{text('einladung.policy.hint')}</p>
    </div>
  )
}
