// Nicht zugeordnete Einträge: einzeln oder mehrere auf einmal einem Thema zuordnen, mit Vorschlag.
import { useState, type CSSProperties } from 'react'
import type { AssignItem, EntrySummary, Field, Suggestion } from '../api-typen.ts'
import { errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { useBereich } from '../kern/bereich.ts'
import { text } from '../texte/index.ts'
import { useLoad } from './laden.ts'
import Meldung, { type NoticeActions } from './Meldung.tsx'
import { START, type Movable, type Notice, type Route } from './route.ts'
import { plain } from './text.tsx'
import './seiten.css'

export interface LooseActions {
  /** Jeder Eintrag in sein eigenes Ziel. */
  assign: (items: AssignItem[]) => void
  /** Ziel für diese Einträge wählen. */
  choose: (entries: Movable[]) => void
  /** Einträge, die schon liegen, woandershin: „Zurück“ führt dorthin, wo man war. */
  move: (entries: Movable[], field: string | null) => void
}

interface Props {
  fields: Field[]
  /** So viele gibt es; ändert sich die Zahl, lädt die Liste neu. */
  count: number
  go: (route: Route) => void
  notice: Notice | null
  actions: NoticeActions
  loose: LooseActions
  busy: boolean
}

const into = (e: EntrySummary): AssignItem => {
  const s = e.suggestion!
  return { kind: e.kind, id: e.id, version: e.version, target: s.topic ? { topic: s.topic.id } : { field: s.field } }
}

/** Knopf mit dem vorgeschlagenen Ziel in der Farbe seines Felds. */
export function Vorschlag({ suggestion, fields, disabled, onTap }: { suggestion: Suggestion; fields: Field[]; disabled: boolean; onTap: () => void }) {
  const { dark } = useNeu()
  const field = fields.find((f) => f.id === suggestion.field)
  if (!field) return null
  const style: CSSProperties = {
    background: dark ? field.tones.evening : field.tones.day,
    color: dark ? field.tones.text_evening : field.tones.text_day,
  }
  return (
    <button type="button" className="vorschlag" style={style} disabled={disabled} onClick={onTap}>
      {text('lose.into', { topic: suggestion.topic?.name ?? field.name })}
    </button>
  )
}

export default function Lose({ fields, count, go, notice, actions, loose, busy }: Props) {
  const { api } = useNeu()
  const nurLesen = useBereich().nurLesen
  const [marked, setMarked] = useState<ReadonlySet<string>>(new Set())
  const { data, error } = useLoad(() => api.entries({ unassigned: true, limit: 100 }), 'lose', `${count}/${notice?.kind ?? ''}`)
  const items = data?.items ?? []
  const chosen = items.filter((e) => marked.has(e.id))
  // Ohne Auswahl gelten die Knöpfe oben für alle.
  const suggested = (chosen.length ? chosen : items).filter((e) => e.suggestion)
  const toggle = (id: string) =>
    setMarked((m) => {
      const next = new Set(m)
      if (!next.delete(id)) next.add(id)
      return next
    })
  const total = data?.total ?? count

  return (
    <div className="seitenkopf lose">
      <div className="kopf">
        <h1 className="lose-titel">{text('lose.title')}</h1>
        <p className="stat da">
          {notice ? (
            <Meldung notice={notice} fields={fields} field={null} actions={actions} />
          ) : total === 0 ? (
            text('lose.done')
          ) : (
            `${text(total === 1 ? 'eintrag.count_one' : 'eintrag.count_other', { count: total })}.`
          )}
        </p>
      </div>
      {error ? (
        <p role="alert">{errorText(text('kern.load'), error)}</p>
      ) : !data ? (
        <p className="leise">{text('kern.loading')}</p>
      ) : (
        items.length > 0 && (
          <>
            <div className="lose-tun">
              {chosen.length > 0 && !nurLesen && (
                <button type="button" className="voll" disabled={busy} onClick={() => loose.choose(chosen)}>
                  {text('lose.where')}
                </button>
              )}
              {suggested.length > 0 && (chosen.length > 0 || items.length > 1) && (
                <button type="button" className={chosen.length ? 'mehr' : 'voll'} disabled={busy} onClick={() => loose.assign(suggested.map(into))}>
                  {text(chosen.length ? 'lose.take' : 'lose.take_all')}
                </button>
              )}
              {items.length > 1 && (
                <button type="button" className="mehr" onClick={() => setMarked(chosen.length ? new Set() : new Set(items.map((e) => e.id)))}>
                  {text(chosen.length ? 'lose.clear' : 'lose.select_all')}
                </button>
              )}
              {chosen.length > 0 && <span role="status">{text('lose.selected', { count: chosen.length })}</span>}
            </div>
            <ul className="lose-liste">
              {items.map((e) => (
                <li key={e.id}>
                  <label>
                    <input type="checkbox" checked={marked.has(e.id)} aria-label={text('lose.select', { title: e.title })} onChange={() => toggle(e.id)} />
                  </label>
                  <button type="button" className="lose-eintrag" onClick={() => go({ ...START, loose: true, entry: { kind: e.kind, id: e.id } })}>
                    <b>{e.title}</b>
                    {e.preview && <span>{plain(e.preview)}</span>}
                  </button>
                  <div className="lose-ziel" hidden={nurLesen}>
                    {e.suggestion && <Vorschlag suggestion={e.suggestion} fields={fields} disabled={busy} onTap={() => loose.assign([into(e)])} />}
                    <button type="button" className="mehr" disabled={busy} onClick={() => loose.choose([e])}>
                      {text(e.suggestion ? 'suche.elsewhere' : 'lose.where')}
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          </>
        )
      )}
    </div>
  )
}
