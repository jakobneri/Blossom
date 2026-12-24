// Bereich „Agenten“: wer verbunden ist, wann zuletzt, und was jeder Agent darf. Nur der Nutzer ändert Rechte.
import { useCallback, useEffect, useEffectEvent, useId, useState } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { fieldTones } from '../kern/farben.ts'
import { text, type TextKey } from '../texte/index.ts'
import type { SettingsApi } from './daten.ts'
import { getDefaultRights, getRights, listAgents, personalWorkspace, putDefaultRights, putRights } from './netz.ts'
import { isMissing } from './fehlt.ts'
import { lastSeen } from './format.ts'
import AgentRemote from './AgentRemote.tsx'
import AgentTeams from './AgentTeams.tsx'
import type { Client, ClientRights, DefaultRights } from './s1b-typen.ts'

/** Die Sichtbarkeit je Feld setzt der Server ab 0.5.14 durch. Bei einem älteren Server lehnt er sie mit 422 ab. */
export const FIELD_VISIBILITY = true

const RIGHTS: [keyof Pick<ClientRights, 'read' | 'save' | 'delete' | 'settings'>, TextKey][] = [
  ['read', 'einstellungen.agents.read'],
  ['save', 'einstellungen.agents.save'],
  ['delete', 'einstellungen.agents.delete'],
  ['settings', 'einstellungen.agents.settings'],
]

export default function Agenten({ c }: { c: SettingsApi }) {
  const [agents, setAgents] = useState<Client[] | null>(null)
  const [error, setError] = useState<unknown>(null)
  const [workspace, setWorkspace] = useState<string | null>(null)
  // Kennt der Server die Rechte noch nicht, steht das einmal oben, die Agenten bleiben sichtbar.
  const [noRights, setNoRights] = useState(false)
  const [noDefault, setNoDefault] = useState(false)
  useEffect(() => {
    let active = true
    personalWorkspace().then((id) => active && setWorkspace(id), () => undefined)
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
  const unknown = noRights || (noDefault && agents.length === 0)
  return (
    <div className="agents">
      {unknown ? (
        <p className="quiet">{text('einstellungen.agents.missing')}</p>
      ) : (
        <>
          <p className="hint">{text('einstellungen.agents.only_you')}</p>
          <p className="hint">{text('einstellungen.agents.open')}</p>
        </>
      )}
      {agents.length === 0 && <p className="quiet">{text('einstellungen.agents.none')}</p>}
      {agents.map((agent) => (
        <Rights
          key={agent.id}
          c={c}
          workspace={workspace}
          title={agent.name}
          note={text('einstellungen.agents.last_seen', { when: lastSeen(agent.last_seen) })}
          agentId={agent.id}
          onMissing={() => setNoRights(true)}
        />
      ))}
      {!unknown && (
        <Rights
          c={c}
          workspace={workspace}
          title={text('einstellungen.agents.default')}
          note={text(noDefault ? 'einstellungen.agents.default_missing' : 'einstellungen.agents.default_hint')}
          agentId={null}
          onMissing={() => setNoDefault(true)}
        />
      )}
    </div>
  )
}

type Loaded = ClientRights | DefaultRights

/** Rechte eines Agenten oder die Vorlage für neue Agenten: dieselben Schalter, nur andere Aufrufe. */
function Rights({
  c,
  workspace,
  title,
  note,
  agentId,
  onMissing,
}: {
  c: SettingsApi
  workspace: string | null
  title: string
  note: string
  /** `null` ist die Vorlage für neue Agenten. */
  agentId: string | null
  onMissing: () => void
}) {
  const [rights, setRights] = useState<Loaded | null>(null)
  const [error, setError] = useState<unknown>(null)
  const load = useCallback((): Promise<Loaded> => (agentId === null ? getDefaultRights() : getRights(agentId)), [agentId])
  const missing = useEffectEvent(onMissing)
  useEffect(() => {
    let active = true
    load().then(
      (r) => active && setRights(r),
      (e: unknown) => {
        if (!active) return
        if (isMissing(e)) missing()
        else setError(e)
      },
    )
    return () => {
      active = false
    }
  }, [load])
  const id = useId()

  const save = async (change: Partial<Loaded>) => {
    if (!rights) return
    const next = { ...rights, ...change }
    setRights(next)
    try {
      const { read, save: s, delete: d, settings, fields, unassigned } = next
      const body = { version: rights.version, read, save: s, delete: d, settings, fields, unassigned }
      setRights(await (agentId === null ? putDefaultRights(body) : putRights(agentId, body)))
      setError(null)
    } catch (e) {
      setError(e)
      const stale = e instanceof ApiError && e.status === 409
      setRights(stale ? await load().catch(() => rights) : rights)
    }
  }

  const visible = workspace && rights ? rights.fields[workspace] : undefined
  const toggleField = (fieldId: string) => {
    if (!rights || !workspace) return
    const all = c.ui.fields.map((f) => f.id)
    const now = visible ?? all
    const next = now.includes(fieldId) ? now.filter((x) => x !== fieldId) : all.filter((x) => now.includes(x) || x === fieldId)
    const fields = { ...rights.fields }
    if (next.length === all.length) delete fields[workspace]
    else fields[workspace] = next
    void save({ fields })
  }

  return (
    <section className="agent group">
      <h2>{title}</h2>
      <p className="quiet">{note}</p>
      {error !== null && <p className="hint warn" role="alert">{errorText(text(rights ? 'einstellungen.agents.saving' : 'kern.load'), error)}</p>}
      {rights && (
        <>
          <p className="label" id={`r-${id}`}>{text('einstellungen.agents.may')}</p>
          <div className="choice" role="group" aria-labelledby={`r-${id}`}>
            {RIGHTS.map(([key, label]) => (
              <button key={key} type="button" role="switch" aria-checked={rights[key]} onClick={() => save({ [key]: !rights[key] })}>
                {text(label)}
              </button>
            ))}
          </div>
          {FIELD_VISIBILITY && (
            <>
              <p className="label" id={`f-${id}`}>{text('einstellungen.agents.sees')}</p>
              <div className="chips" role="group" aria-labelledby={`f-${id}`}>
                {c.ui.fields.map((f) => {
                  const tones = fieldTones(f, c.ui.colors.calm)
                  const on = visible === undefined || visible.includes(f.id)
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
              <p className="hint">
                {text('einstellungen.agents.hint_fields')} {text('einstellungen.agents.teams')}
              </p>
            </>
          )}
          {agentId !== null && <AgentTeams agent={agentId} />}
          {agentId !== null && <AgentRemote agent={agentId} />}
        </>
      )}
    </section>
  )
}
