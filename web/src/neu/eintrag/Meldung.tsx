// Rückmeldung nach Speichern und Zuordnen, mit den Wegen zum Korrigieren.
import type { CSSProperties } from 'react'
import type { Field, Suggestion } from '../api-typen.ts'
import { useNeu } from '../kern/kontext.ts'
import { text } from '../texte/index.ts'
import type { Notice } from './route.ts'

export interface NoticeActions {
  /** Doch lieber in dieses Ziel. */
  rather: (s: Suggestion) => void
  elsewhere: () => void
  undo: () => void
  always: () => void
}

interface Props {
  notice: Notice
  fields: Field[]
  /** Offenes Feld: Ziele darin sind unterstrichen, andere stehen in ihrer Farbe. */
  field: string | null
  actions: NoticeActions
}

function moved({ count, place }: Notice & { kind: 'moved' }): string {
  if (place === undefined) return count === 1 ? text('meldung.moved_one') : text('meldung.moved_many', { count })
  if (place === null || count > 1) return text('meldung.placed_many', { count })
  return text('meldung.placed_one', { place })
}

const ruled = ({ word, place }: Notice & { kind: 'rule' }) =>
  place ? text('meldung.rule_done_place', { word, place }) : text('meldung.rule_done', { word })

export default function Meldung({ notice, fields, field, actions }: Props) {
  const { dark } = useNeu()
  const color = (id: string): CSSProperties | undefined => {
    const tones = fields.find((f) => f.id === id)?.tones
    return tones && id !== field
      ? { background: dark ? tones.evening : tones.day, color: dark ? tones.text_evening : tones.text_day }
      : undefined
  }
  switch (notice.kind) {
    case 'saved': {
      const at = notice.entry.placement
      const place = at?.topic?.name ?? fields.find((f) => f.id === at?.field)?.name ?? ''
      // Kennt der Server weniger als zwei andere Ziele, füllen Themen desselben Felds auf.
      const near = fields.find((f) => f.id === at?.field)?.topics ?? []
      const others: Suggestion[] = [...notice.others]
      for (const t of near) {
        if (t.id !== at?.topic?.id && !others.some((o) => o.topic?.id === t.id))
          others.push({ field: t.field, topic: { id: t.id, name: t.name }, confidence: 0, reason: 'topic' })
      }
      return (
        <span className="meldung" role="status">
          {text('meldung.saved', { place })} {others.length > 0 && `${text('meldung.rather')} `}
          {others.slice(0, 2).map((s, i, all) => (
            <span key={s.topic?.id ?? s.field}>
              <button type="button" className={`verweis${s.field === field ? ' hier' : ''}`} style={color(s.field)} onClick={() => actions.rather(s)}>
                {s.topic?.name ?? fields.find((f) => f.id === s.field)?.name}
              </button>
              {i < all.length - 1 ? ', ' : ` ${text('meldung.or')} `}
            </span>
          ))}
          <button type="button" className="mehr" onClick={actions.elsewhere}>
            {text(others.length ? 'meldung.elsewhere' : 'meldung.rather_elsewhere')}
          </button>
          ?
        </span>
      )
    }
    case 'moved':
      return (
        <span className="meldung" role="status">
          {moved(notice)}{' '}
          <button type="button" className="mehr" onClick={actions.undo}>
            {text('meldung.undo')}
          </button>
          {notice.offer && (
            <button type="button" className="mehr auch" onClick={actions.always}>
              {notice.place
                ? text('meldung.rule_place', { word: notice.offer.words[0], place: notice.place })
                : text('meldung.rule', { word: notice.offer.words[0] })}
            </button>
          )}
        </span>
      )
    default:
      return (
        <span className="meldung" role={notice.kind === 'failed' ? 'alert' : 'status'}>
          {notice.kind === 'undone' ? text('meldung.undone') : notice.kind === 'rule' ? ruled(notice) : notice.message}
        </span>
      )
  }
}
