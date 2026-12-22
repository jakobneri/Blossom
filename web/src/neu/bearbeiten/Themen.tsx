// Themen anlegen, umbenennen, zusammenlegen und in ein anderes Feld verschieben. Alles mit Knöpfen, ohne Ziehen.
import { useState } from 'react'
import type { Field, Topic } from '../api-typen.ts'
import { ApiError, errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import type { Route } from '../eintrag/route.ts'
import { text } from '../texte/index.ts'
import './bearbeiten.css'

interface Props {
  field: Field
  fields: Field[]
  /** Das offene Thema; ohne es gibt es nur „Thema anlegen“. */
  topic: Topic | null
  go: (route: Route) => void
  /** Zahlen und Themen haben sich geändert. */
  onChanged: () => void
}

type Panel = null | 'new' | 'rename' | 'merge' | 'move'

export default function Themen({ field, fields, topic, go, onChanged }: Props) {
  const { api } = useNeu()
  const [panel, setPanel] = useState<Panel>(null)
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  /** Gibt es den Namen schon, bieten wir an, beide zusammenzulegen. */
  const [twin, setTwin] = useState<Topic | null>(null)

  const close = () => {
    setPanel(null)
    setError(null)
    setTwin(null)
  }
  const open = (next: Panel) => {
    setPanel(next)
    setName(next === 'rename' ? (topic?.name ?? '') : '')
    setError(null)
    setTwin(null)
  }

  const run = async (job: () => Promise<void>) => {
    setBusy(true)
    setError(null)
    try {
      await job()
      close()
    } catch (e) {
      if (e instanceof ApiError && e.status === 409 && e.body.error === 'topic_exists') {
        setError(text('thema.exists'))
        const wanted = name.trim().toLowerCase()
        setTwin(field.topics.find((t) => t.name.toLowerCase() === wanted && t.id !== topic?.id) ?? null)
      } else setError(errorText(text('thema.failed'), e))
    }
    setBusy(false)
  }

  const create = () =>
    run(async () => {
      const made = await api.createTopic({ name: name.trim(), field: field.id })
      onChanged()
      go({ field: field.id, topic: made.id, entry: null })
    })
  const rename = () =>
    run(async () => {
      await api.updateTopic(topic!.id, { name: name.trim(), version: topic!.version })
      onChanged()
    })
  const merge = (into: Topic) =>
    run(async () => {
      await api.mergeTopic(topic!.id, { into: into.id, version: topic!.version })
      onChanged()
      go({ field: into.field, topic: into.id, entry: null })
    })
  const move = (to: Field) =>
    run(async () => {
      await api.updateTopic(topic!.id, { field: to.id, version: topic!.version })
      onChanged()
      go({ field: to.id, topic: topic!.id, entry: null })
    })

  const form = (label: string, submit: () => void, action: string) => (
    <form
      className="themenform"
      onSubmit={(e) => {
        e.preventDefault()
        if (name.trim() && !busy) submit()
      }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.stopPropagation()
          close()
        }
      }}
    >
      <label>
        <span className="nur-lesen">{label}</span>
        <input autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder={label} maxLength={80} />
      </label>
      <button type="submit" disabled={busy || !name.trim()}>
        {action}
      </button>
      <button type="button" onClick={close}>
        {text('thema.cancel')}
      </button>
    </form>
  )

  const siblings = field.topics.filter((t) => t.id !== topic?.id)
  const otherFields = fields.filter((f) => f.id !== field.id)

  return (
    <div className="themenpflege" role="group" aria-label={text('thema.care')}>
      <div className="knoepfe">
        {!topic && (
          <button type="button" aria-expanded={panel === 'new'} onClick={() => open(panel === 'new' ? null : 'new')}>
            {text('thema.new')}
          </button>
        )}
        {topic && (
          <>
            <button type="button" aria-expanded={panel === 'rename'} onClick={() => open(panel === 'rename' ? null : 'rename')}>
              {text('thema.rename')}
            </button>
            <button type="button" aria-expanded={panel === 'merge'} onClick={() => open(panel === 'merge' ? null : 'merge')}>
              {text('thema.merge')}
            </button>
            {otherFields.length > 0 && (
              <button type="button" aria-expanded={panel === 'move'} onClick={() => open(panel === 'move' ? null : 'move')}>
                {text('thema.move')}
              </button>
            )}
          </>
        )}
      </div>
      {panel === 'new' && form(text('thema.name'), create, text('thema.add'))}
      {panel === 'rename' && form(text('thema.name'), rename, text('thema.save'))}
      {panel === 'merge' &&
        (siblings.length ? (
          <div className="ziele" role="group" aria-label={text('thema.merge_into')}>
            <span>{text('thema.merge_into')}</span>
            {siblings.map((t) => (
              <button key={t.id} type="button" disabled={busy} onClick={() => merge(t)}>
                {t.name}
              </button>
            ))}
          </div>
        ) : (
          <p className="leise">{text('thema.none_other')}</p>
        ))}
      {panel === 'move' && (
        <div className="ziele" role="group" aria-label={text('thema.move_to')}>
          <span>{text('thema.move_to')}</span>
          {otherFields.map((f) => (
            <button key={f.id} type="button" disabled={busy} onClick={() => move(f)}>
              {f.name}
            </button>
          ))}
        </div>
      )}
      {error && (
        <p role="alert">
          {error}
          {twin && topic && (
            <>
              {' '}
              <button type="button" disabled={busy} onClick={() => merge(twin)}>
                {text('thema.merge_offer', { name: twin.name })}
              </button>
            </>
          )}
        </p>
      )}
    </div>
  )
}
