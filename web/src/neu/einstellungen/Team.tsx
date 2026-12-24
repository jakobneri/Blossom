// Bereich „Team“: Teams, Mitglieder, Einladen per E-Mail. Die Felder eines Teams baut W4.
import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { text, type TextKey } from '../texte/index.ts'
import Einladung, { Richtlinie } from './Einladung.tsx'
import Vorschlaege from './Vorschlaege.tsx'
import { personalWorkspace } from './netz.ts'
import { teamsWithPolicy } from './team-netz.ts'
import { members as loadMembers, removeMember, setMember } from './netz2.ts'
import type { Member, Role, Workspace } from './s2-typen.ts'

const ROLES: [Role, TextKey][] = [
  ['guest', 'einstellungen.team.role.guest'],
  ['member', 'einstellungen.team.role.member'],
  ['admin', 'einstellungen.team.role.admin'],
  ['owner', 'einstellungen.team.role.owner'],
]

/** Was der Server beim Ändern der Mitglieder ablehnt, in Worten. */
function memberError(error: unknown): string {
  const status = error instanceof ApiError ? error.status : 0
  const reason = status === 404 ? 'einstellungen.team.err.no_account' : status === 409 ? 'einstellungen.team.err.last_owner' : null
  const action = text('einstellungen.team.changing')
  return reason ? text('kern.failed', { action, reason: text(reason) }) : errorText(action, error)
}

export default function Team() {
  const [teams, setTeams] = useState<(Workspace & { agent_write?: 'on' | 'off' })[] | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [personal, setPersonal] = useState<string | null>(null)
  useEffect(() => {
    let active = true
    personalWorkspace().then((id) => active && setPersonal(id), () => undefined)
    teamsWithPolicy().then((all) => active && setTeams(all as never), (e: unknown) => active && setError(e))
    return () => {
      active = false
    }
  }, [])
  if (!teams) return error ? <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p> : <p className="hint">{text('kern.loading')}</p>
  if (!teams.length) return <p className="quiet">{text('einstellungen.team.only_you')}</p>
  return (
    <div className="team">
      <Vorschlaege personal={personal} />
      {teams.map((t) => (
        <TeamBlock key={t.id} team={t} />
      ))}
    </div>
  )
}

function TeamBlock({ team }: { team: Workspace & { agent_write?: 'on' | 'off' } }) {
  const [list, setList] = useState<Member[] | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [email, setEmail] = useState('')
  const [role, setRole] = useState<Role>('member')
  const canManage = team.role === 'admin' || team.role === 'owner'
  const load = useCallback(async () => {
    try {
      setList(await loadMembers(team.id))
    } catch (e) {
      setError(e)
    }
  }, [team.id])
  useEffect(() => {
    void load()
  }, [load])

  const act = async (action: () => Promise<void>) => {
    try {
      await action()
      setProblem(null)
      await load()
    } catch (e) {
      setProblem(memberError(e))
    }
  }
  const add = (e: FormEvent) => {
    e.preventDefault()
    const address = email.trim()
    if (address) void act(async () => { await setMember(team.id, address, role); setEmail('') })
  }

  return (
    <section className="group">
      <h2>{team.name}</h2>
      <p className="quiet">{text('einstellungen.team.your_role', { role: text(ROLES.find(([r]) => r === team.role)?.[1] ?? 'einstellungen.team.role.member') })}</p>
      {error !== null && <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p>}
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      <ul className="members">
        {(list ?? []).map((m) => (
          <li key={m.user_id}>
            <b>{m.name ?? m.email}</b> {m.name && <span className="quiet">{m.email}</span>}{' '}
            {canManage && m.role !== 'owner' ? (
              <select className="field-input slim" aria-label={text('einstellungen.team.role')} value={m.role} onChange={(e) => void act(() => setMember(team.id, m.email, e.target.value as Role))}>
                {ROLES.filter(([r]) => r !== 'owner' || team.role === 'owner').map(([r, k]) => <option key={r} value={r}>{text(k)}</option>)}
              </select>
            ) : (
              <span className="quiet">{text(ROLES.find(([r]) => r === m.role)?.[1] ?? 'einstellungen.team.role.member')}</span>
            )}{' '}
            {canManage && m.role !== 'owner' && (
              <button type="button" className="link" onClick={() => void act(() => removeMember(team.id, m.user_id))}>{text('einstellungen.team.remove')}</button>
            )}
          </li>
        ))}
      </ul>
      {canManage && (
        <form className="actions" onSubmit={add}>
          <input className="field-input" type="email" required placeholder={text('einstellungen.team.email')} aria-label={text('einstellungen.team.email')} value={email} onChange={(e) => setEmail(e.target.value)} />
          <select className="field-input slim" aria-label={text('einstellungen.team.role')} value={role} onChange={(e) => setRole(e.target.value as Role)}>
            {ROLES.filter(([r]) => r !== 'owner').map(([r, k]) => <option key={r} value={r}>{text(k)}</option>)}
          </select>
          <button type="submit" className="link strong">{text('einstellungen.team.invite')}</button>
        </form>
      )}
      {canManage && <p className="hint">{text('einstellungen.team.invite_hint')}</p>}
      {canManage && <Einladung team={team.id} isOwner={team.role === 'owner'} />}
      {canManage && <Richtlinie team={team.id} value={team.agent_write ?? 'on'} />}
    </section>
  )
}
