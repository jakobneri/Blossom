// Pro Agent: in welchen Teams verbundener Server er arbeiten darf. Dafür braucht er dort einen eigenen
// Agent-Token; die Freigabe gilt als Zustimmung, deshalb steht der Hinweis dabei.
import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { grantRemote, remoteGrants, remoteInstances, revokeRemote, type RemoteGrant, type RemoteInstance } from './remote-netz.ts'

export default function AgentRemote({ agent }: { agent: string }) {
  const [remotes, setRemotes] = useState<RemoteInstance[] | null>(null)
  const [grants, setGrants] = useState<RemoteGrant[]>([])
  const [remote, setRemote] = useState('')
  const [team, setTeam] = useState('')
  const [token, setToken] = useState('')
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)

  const load = useCallback(async () => {
    try {
      const [r, g] = await Promise.all([remoteInstances(), remoteGrants(agent)])
      setRemotes(r)
      setGrants(g)
      setRemote((cur) => cur || r[0]?.id || '')
    } catch (e) {
      setProblem(errorText(text('kern.load'), e))
    }
  }, [agent])
  useEffect(() => {
    void load()
  }, [load])

  if (!remotes || remotes.length === 0) return null

  const grant = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setProblem(null)
    try {
      await grantRemote(agent, remote, { workspace: team.trim(), token: token.trim() })
      setTeam('')
      setToken('')
      await load()
    } catch (err) {
      const reason = err instanceof ApiError && err.status === 422 ? text('verbunden.grant.invalid') : null
      setProblem(reason ? `${text('verbunden.grant.failed')}: ${reason}` : errorText(text('verbunden.grant.failed'), err))
    }
    setBusy(false)
  }
  const revoke = async (id: string) => {
    try {
      await revokeRemote(agent, id)
      await load()
    } catch (err) {
      setProblem(errorText(text('verbunden.grant.revoke_failed'), err))
    }
  }

  return (
    <div className="remote-grants">
      <p className="label">{text('verbunden.grant.title')}</p>
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      <ul className="members">
        {grants.map((g) => (
          <li key={g.remote_id}>
            {text('verbunden.grant.line', { team: g.workspace, server: g.remote_name })}{' '}
            <button type="button" className="link" onClick={() => void revoke(g.remote_id)}>{text('verbunden.grant.revoke')}</button>
          </li>
        ))}
      </ul>
      <form className="actions" onSubmit={grant}>
        <select className="field-input slim" aria-label={text('verbunden.grant.server')} value={remote} onChange={(e) => setRemote(e.target.value)}>
          {remotes.map((r) => <option key={r.id} value={r.id}>{r.name}</option>)}
        </select>
        <input className="field-input" required placeholder={text('verbunden.grant.team')} aria-label={text('verbunden.grant.team')} value={team} onChange={(e) => setTeam(e.target.value)} />
        <input className="field-input" required type="password" autoComplete="off" placeholder={text('verbunden.grant.token')} aria-label={text('verbunden.grant.token')} value={token} onChange={(e) => setToken(e.target.value)} />
        <button type="submit" className="link strong" disabled={busy}>{text(busy ? 'verbunden.grant.working' : 'verbunden.grant.add')}</button>
      </form>
      <p className="hint">{text('verbunden.grant.token_hint')}</p>
      <p className="hint">{text('verbunden.grant.warn')}</p>
    </div>
  )
}
