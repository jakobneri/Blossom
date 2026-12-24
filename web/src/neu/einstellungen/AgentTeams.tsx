// Pro Agent: in welchen Teams er arbeiten darf. Die Freigabe gilt als Zustimmung, deshalb steht der Hinweis dabei.
import { useEffect, useId, useState } from 'react'
import { errorText } from '../kern/api.ts'
import { text } from '../texte/index.ts'
import { grantedTeams, grantTeams, teamsWithPolicy, type TeamRef } from './team-netz.ts'

export default function AgentTeams({ agent }: { agent: string }) {
  const [teams, setTeams] = useState<TeamRef[] | null>(null)
  const [granted, setGranted] = useState<string[]>([])
  const [problem, setProblem] = useState<string | null>(null)
  const id = useId()
  useEffect(() => {
    let active = true
    Promise.all([teamsWithPolicy(), grantedTeams(agent)]).then(
      ([t, g]) => {
        if (!active) return
        setTeams(t)
        setGranted(g)
      },
      (e: unknown) => active && setProblem(errorText(text('kern.load'), e)),
    )
    return () => {
      active = false
    }
  }, [agent])

  if (problem) return <p className="hint warn" role="alert">{problem}</p>
  if (!teams) return null
  const toggle = async (team: string) => {
    const next = granted.includes(team) ? granted.filter((x) => x !== team) : [...granted, team]
    const before = granted
    setGranted(next)
    try {
      await grantTeams(agent, next)
      setProblem(null)
    } catch (e) {
      setGranted(before)
      setProblem(errorText(text('einladung.grant.failed'), e))
    }
  }
  return (
    <>
      <p className="label" id={`t-${id}`}>{text('einladung.grant.title')}</p>
      {teams.length === 0 && <p className="quiet">{text('einladung.grant.none')}</p>}
      <div className="chips" role="group" aria-labelledby={`t-${id}`}>
        {teams.map((t) => (
          <button key={t.id} type="button" role="switch" aria-checked={granted.includes(t.id)} className="chip plain" onClick={() => void toggle(t.id)}>
            {t.name}
          </button>
        ))}
      </div>
      {teams.length > 0 && <p className="hint">{text('einladung.grant.warn')}</p>}
      {teams.some((t) => granted.includes(t.id) && t.agent_write === 'off') && <p className="hint">{text('einladung.grant.readonly')}</p>}
    </>
  )
}
