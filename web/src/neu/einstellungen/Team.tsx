// Bereich „Team“: Teams, Mitglieder, Einladen per E-Mail. Die Felder eines Teams baut W4.
import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { errorText } from '../kern/api.ts'
import { text, type TextKey } from '../texte/index.ts'
import { members as loadMembers, removeMember, setMember, workspaces as loadWorkspaces } from './netz2.ts'
import type { Member, Role, Workspace } from './s2-typen.ts'

const ROLES: [Role, TextKey][] = [
  ['guest', 'einstellungen.team.role.guest'],
  ['member', 'einstellungen.team.role.member'],
  ['admin', 'einstellungen.team.role.admin'],
  ['owner', 'einstellungen.team.role.owner'],
]

export default function Team() {
  const [teams, setTeams] = useState<Workspace[] | null>(null)
  const [error, setError] = useState<unknown>(null)
  useEffect(() => {
    let active = true
    loadWorkspaces().then((all) => active && setTeams(all.filter((w) => w.kind === 'team')), (e: unknown) => active && setError(e))
    return () => {
      active = false
    }
  }, [])
  if (!teams) return error ? <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p> : <p className="hint">{text('kern.loading')}</p>
  if (!teams.length) return <p className="quiet">{text('einstellungen.team.only_you')}</p>
  return (
    <div className="team">
      {teams.map((t) => (
        <TeamBlock key={t.id} team={t} />
      ))}
    </div>
  )
}

function TeamBlock({ team }: { team: Workspace }) {
  const [list, setList] = useState<Member[] | null>(null)
  const [error, setError] = useState<unknown>(null)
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
      setError(null)
      await load()
    } catch (e) {
      setError(e)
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
      {error !== null && <p className="hint warn" role="alert">{errorText(text('einstellungen.team.acting'), error)}</p>}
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
    </section>
  )
}
