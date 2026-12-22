// Bereich „Agenten“: wer verbunden ist, wann zuletzt, und was jeder Agent darf. Nur der Nutzer ändert Rechte.
import { useCallback, useEffect, useId, useState } from 'react'
import { ApiError, errorText } from '../kern/api.ts'
import { fieldTones } from '../kern/farben.ts'
import { text, type TextKey } from '../texte/index.ts'
import type { SettingsApi } from './daten.ts'
import { getDefaultRights, getRights, listAgents, personalWorkspace, putDefaultRights, putRights } from './netz.ts'
import { lastSeen } from './format.ts'
import type { Client, ClientRights, ClientRightsUpdate, DefaultRights } from './s1b-typen.ts'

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
  return (
    <div className="agents">
      <p className="hint">{text('einstellungen.agents.only_you')}</p>
      <p className="hint">{text('einstellungen.agents.open')}</p>
      {agents.length === 0 && <p className="quiet">{text('einstellungen.agents.none')}</p>}
      {agents.map((agent) => (
        <Rights
          key={agent.id}
          c={c}
          workspace={workspace}
          title={agent.name}
          note={text('einstellungen.agents.last_seen', { when: lastSeen(agent.last_seen) })}
          load={() => getRights(agent.id)}
          save={(body) => putRights(agent.id, body)}
        />
      ))}
      <Rights
        c={c}
        workspace={workspace}
        title={text('einstellungen.agents.default')}
        note={text('einstellungen.agents.default_hint')}
        load={getDefaultRights}
        save={putDefaultRights}
      />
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
  load,
  save: put,
}: {
  c: SettingsApi
  workspace: string | null
  title: string
  note: string
  load: () => Promise<Loaded>
  save: (body: ClientRightsUpdate) => Promise<Loaded>
}) {
  const [rights, setRights] = useState<Loaded | null>(null)
  const [error, setError] = useState<unknown>(null)
  const reload = useCallback(async () => {
    try {
      setRights(await load())
    } catch (e) {
      setError(e)
    }
  }, [load])
  useEffect(() => {
    void reload()
  }, [reload])
  const id = useId()

  const save = async (change: Partial<Loaded>) => {
    if (!rights) return
    const next = { ...rights, ...change }
    setRights(next)
    try {
      const { read, save: s, delete: d, settings, fields, unassigned } = next
      setRights(await put({ version: rights.version, read, save: s, delete: d, settings, fields, unassigned }))
      setError(null)
    } catch (e) {
      setError(e)
      if (e instanceof ApiError && e.status === 409) await reload()
      else setRights(rights)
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
      {error !== null && <p className="hint warn" role="alert">{errorText(text('einstellungen.agents.saving'), error)}</p>}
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
    </section>
  )
}
