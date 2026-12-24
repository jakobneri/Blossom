// Bereich „Team“: Verbindung zu einem Server, auf dem ein Team liegt (ADR 0030). Die Einträge
// bleiben dort; dieser Server reicht sie nur durch.
import { useCallback, useEffect, useState, type FormEvent } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { currentLocale, text } from '../texte/index.ts'
import { linkRemote, listRemotes, remoteTeams, unlinkRemote, type RemoteInstance, type RemoteTeam } from './team-netz.ts'

const day = (ts: number | null) => (ts ? new Date(ts).toLocaleDateString(currentLocale(), { day: 'numeric', month: 'long' }) : text('einladung.remote.never'))

function linkError(error: unknown): string {
  const action = text('einladung.remote.link_failed')
  if (error instanceof ApiError && error.status === 403) return `${action}: ${text('einladung.remote.admin_only')}`
  if (error instanceof ApiError && error.status === 409) return `${action}: ${text('einladung.remote.already')}`
  return errorText(action, error)
}

export default function Verbunden() {
  const [list, setList] = useState<RemoteInstance[] | null>(null)
  const [teams, setTeams] = useState<Record<string, RemoteTeam[] | null>>({})
  const [name, setName] = useState('')
  const [url, setUrl] = useState('')
  const [token, setToken] = useState('')
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)

  const load = useCallback(async () => {
    try {
      setList(await listRemotes())
    } catch (e) {
      setProblem(errorText(text('kern.load'), e))
    }
  }, [])
  useEffect(() => {
    void load()
  }, [load])

  const show = async (id: string) => {
    setTeams((t) => ({ ...t, [id]: null }))
    try {
      const found = await remoteTeams(id)
      setTeams((t) => ({ ...t, [id]: found }))
    } catch (e) {
      setTeams((t) => {
        const { [id]: _drop, ...rest } = t
        return rest
      })
      setProblem(errorText(text('einladung.remote.teams_failed'), e))
    }
  }

  const link = async (e: FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setProblem(null)
    try {
      const made = await linkRemote({ name: name.trim(), url: url.trim(), token: token.trim() })
      setName('')
      setUrl('')
      setToken('')
      setTeams((t) => ({ ...t, [made.id]: made.teams }))
      await load()
    } catch (err) {
      setProblem(linkError(err))
    }
    setBusy(false)
  }

  const unlink = async (id: string) => {
    try {
      await unlinkRemote(id)
      await load()
    } catch (err) {
      setProblem(errorText(text('einladung.remote.unlink_failed'), err))
    }
  }

  return (
    <div className="remotes">
      <p className="hint">{text('einladung.remote.hint')}</p>
      {problem && <p className="hint warn" role="alert">{problem}</p>}
      {list && list.length === 0 && <p className="quiet">{text('einladung.remote.none')}</p>}
      <ul className="members">
        {(list ?? []).map((r) => (
          <li key={r.id}>
            <b>{r.name}</b> <span className="quiet">{r.base_url}</span>{' '}
            <span className="quiet">{text('einladung.remote.checked', { date: day(r.last_ok_at) })}</span>{' '}
            <button type="button" className="link" onClick={() => void show(r.id)}>{text('einladung.remote.teams')}</button>{' '}
            <button type="button" className="link" onClick={() => void unlink(r.id)}>{text('einladung.remote.unlink')}</button>
            {r.id in teams && (
              <ul>
                {teams[r.id] === null && <li className="quiet">{text('kern.loading')}</li>}
                {teams[r.id]?.length === 0 && <li className="quiet">{text('einladung.remote.no_teams')}</li>}
                {(teams[r.id] ?? []).map((t) => (
                  <li key={t.id}>{text('einladung.remote.team_line', { name: t.name, role: t.role })}</li>
                ))}
              </ul>
            )}
          </li>
        ))}
      </ul>
      <form className="actions" onSubmit={link}>
        <input className="field-input" required placeholder={text('einladung.remote.name')} aria-label={text('einladung.remote.name')} value={name} onChange={(e) => setName(e.target.value)} />
        <input className="field-input" required type="url" placeholder="https://blossom.example.com" aria-label={text('einladung.remote.url')} value={url} onChange={(e) => setUrl(e.target.value)} />
        <input className="field-input" required type="password" autoComplete="off" placeholder={text('einladung.remote.token')} aria-label={text('einladung.remote.token')} value={token} onChange={(e) => setToken(e.target.value)} />
        <button type="submit" className="link strong" disabled={busy}>{text(busy ? 'einladung.remote.linking' : 'einladung.remote.link')}</button>
      </form>
      <p className="hint">{text('einladung.remote.token_hint')}</p>
    </div>
  )
}
