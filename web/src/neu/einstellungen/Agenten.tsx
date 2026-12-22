// Bereich „Agenten“: wer verbunden ist, wann zuletzt, und was jeder Agent darf. Nur der Nutzer ändert Rechte.
import { useCallback, useEffect, useState } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { fieldTones } from '../kern/farben.ts'
import { text, type TextKey } from '../texte/index.ts'
import type { SettingsApi } from './daten.ts'
import { getRights, listAgents, putRights } from './netz.ts'
import { lastSeen } from './format.ts'
import type { Client, ClientRights } from './s1b-typen.ts'

const RIGHTS: [keyof Pick<ClientRights, 'read' | 'save' | 'delete' | 'settings'>, TextKey][] = [
  ['read', 'einstellungen.agents.read'],
  ['save', 'einstellungen.agents.save'],
  ['delete', 'einstellungen.agents.delete'],
  ['settings', 'einstellungen.agents.settings'],
]

export default function Agenten({ c }: { c: SettingsApi }) {
  const [agents, setAgents] = useState<Client[] | null>(null)
  const [error, setError] = useState<unknown>(null)
  useEffect(() => {
    let active = true
    listAgents().then(
      (list) => active && setAgents(list),
      (e: unknown) => active && setError(e),
    )
    return () => {
      active = false
    }
  }, [])

  if (error) return <p className="hint warn" role="alert">{errorText(text('kern.load'), error)}</p>
  if (!agents) return <p className="hint">{text('kern.loading')}</p>
  return (
    <div className="agents">
      <p className="hint">{text('einstellungen.agents.only_you')}</p>
      <p className="hint">{text('einstellungen.agents.open')}</p>
      {agents.length === 0 && <p className="quiet">{text('einstellungen.agents.none')}</p>}
      {agents.map((agent) => (
        <Agent key={agent.id} agent={agent} c={c} />
      ))}
    </div>
  )
}

function Agent({ agent, c }: { agent: Client; c: SettingsApi }) {
  const [rights, setRights] = useState<ClientRights | null>(null)
  const [error, setError] = useState<unknown>(null)
  const load = useCallback(async () => {
    try {
      setRights(await getRights(agent.id))
    } catch (e) {
      setError(e)
    }
  }, [agent.id])
  useEffect(() => {
    void load()
  }, [load])

  const save = async (change: Partial<ClientRights>) => {
    if (!rights) return
    const next = { ...rights, ...change }
    setRights(next)
    try {
      const { read, save: s, delete: d, settings, fields, unassigned } = next
      setRights(await putRights(agent.id, { version: rights.version, read, save: s, delete: d, settings, fields, unassigned }))
      setError(null)
    } catch (e) {
      setError(e)
      if (e instanceof ApiError && e.status === 409) await load()
      else setRights(rights)
    }
  }

  const seen = rights?.fields ?? null
  const toggleField = (id: string) => {
    const all = c.ui.fields.map((f) => f.id)
    const now = seen ?? all
    const next = now.includes(id) ? now.filter((x) => x !== id) : all.filter((x) => now.includes(x) || x === id)
    void save({ fields: next.length === all.length ? null : next })
  }

  return (
    <section className="agent group">
      <h2>{agent.name}</h2>
      <p className="quiet">{text('einstellungen.agents.last_seen', { when: lastSeen(agent.last_seen) })}</p>
      {error !== null && <p className="hint warn" role="alert">{errorText(text('einstellungen.agents.saving'), error)}</p>}
      {rights && (
        <>
          <p className="label" id={`r-${agent.id}`}>{text('einstellungen.agents.may')}</p>
          <div className="choice" role="group" aria-labelledby={`r-${agent.id}`}>
            {RIGHTS.map(([key, label]) => (
              <button key={key} type="button" role="switch" aria-checked={rights[key]} onClick={() => save({ [key]: !rights[key] })}>
                {text(label)}
              </button>
            ))}
          </div>
          <p className="label" id={`f-${agent.id}`}>{text('einstellungen.agents.sees')}</p>
          <div className="chips" role="group" aria-labelledby={`f-${agent.id}`}>
            {c.ui.fields.map((f) => {
              const tones = fieldTones(f, c.ui.colors.calm)
              const on = seen === null || seen.includes(f.id)
              return (
                <button
                  key={f.id}
                  type="button"
                  role="switch"
                  aria-checked={on}
                  className="chip"
                  style={on ? { background: tones.day, color: tones.text_day } : undefined}
                  onClick={() => toggleField(f.id)}
                >
                  {f.name}
                </button>
              )
            })}
            <button type="button" role="switch" aria-checked={rights.unassigned} className="chip plain" onClick={() => save({ unassigned: !rights.unassigned })}>
              {text('einstellungen.agents.unassigned')}
            </button>
          </div>
          <p className="hint">{text('einstellungen.agents.hint_fields')}</p>
        </>
      )}
    </section>
  )
}
