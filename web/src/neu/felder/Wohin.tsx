// „Wohin mit …?“ als einfache Liste: am Handy ein Blatt von unten, am Rechner ein Fenster in der Mitte.
// Oben steht, wo der Eintrag liegt, dann der beste Vorschlag, dann alle Felder zum Aufklappen mit ihren Themen.
// Ein Tipp auf eine Zeile ordnet sofort zu; die Meldung mit „Rückgängig“ kommt danach auf der Seite.
import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react'
import type { Field, FieldId, Target } from '../api-typen.ts'
import { useNeu } from '../kern/kontext.ts'
import { useHandy } from '../kern/Unten.tsx'
import { text } from '../texte/index.ts'
import { topicFilter, type Pick } from './ziele.ts'
import { useSuggest } from './zeit.ts'

interface Props {
  pick: Pick
  fields: Field[]
  busy: boolean
  error: string | null
  onChoose: (target: Target) => void
  /** Nur beim Speichern eines neuen Eintrags: der Server legt ihn ab. */
  onLater: (() => void) | null
  onCancel: () => void
}

interface Row {
  key: string
  label: string
  note?: string
  target: Target
  disabled?: boolean
}

const tone = (f: Field, dark: boolean): CSSProperties => ({
  background: dark ? f.tones.evening : f.tones.day,
  color: dark ? f.tones.text_evening : f.tones.text_day,
})

export default function Wohin({ pick, fields, busy, error, onChoose, onLater, onCancel }: Props) {
  const { api, dark } = useNeu()
  const handy = useHandy()
  const [filter, setFilter] = useState('')
  const [opened, setOpened] = useState<Set<FieldId>>(() => new Set(pick.field ? [pick.field] : []))
  const input = useRef<HTMLInputElement>(null)
  const { suggest } = useSuggest(api, pick.draft ?? pick.title)

  useEffect(() => {
    // Am Handy würde die Tastatur die Liste verdecken.
    if (!handy) input.current?.focus()
  }, [handy])

  const typed = filter.trim()
  const here = (field: FieldId, topic: string | null) => pick.here.some((h) => h.field === field && h.topic === topic)
  const nameOf = (field: FieldId, topic: string | null) => {
    const f = fields.find((x) => x.id === field)
    const t = topic ? f?.topics.find((x) => x.id === topic)?.name : null
    return t ?? f?.name ?? ''
  }

  const fits = useMemo(() => topicFilter(fields, filter), [fields, filter])
  const blocks = useMemo(() => {
    const matched = fields.map((f) => f.topics.filter((t) => fits(t.name)))
    const none = !!typed && matched.every((l) => l.length === 0)
    return fields.flatMap((f, i) => {
      const rows: Row[] = matched[i].map((t) => ({ key: t.id, label: t.name, target: { topic: t.id }, disabled: here(f.id, t.id) }))
      if (!typed) rows.push({ key: 'field', label: text('ziel.no_topic'), target: { field: f.id }, disabled: here(f.id, null) })
      else if (none) rows.push({ key: 'new', label: text('ziel.new_in_field', { text: typed, field: f.name }), target: { field: f.id, new_topic: typed } })
      return typed && !rows.length ? [] : [{ field: f, rows }]
    })
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fields, fits, typed, pick.here])

  const best = suggest?.suggestion ?? null
  const bestRow: Row | null = best && !here(best.field, best.topic?.id ?? null)
    ? { key: 'best', label: nameOf(best.field, best.topic?.id ?? null), note: best.topic ? nameOf(best.field, null) : undefined, target: best.topic ? { topic: best.topic.id } : { field: best.field } }
    : null

  const live = blocks.flatMap((b) => b.rows).filter((r) => !r.disabled)
  const many = pick.items.length > 1
  const place = pick.here.length ? nameOf(pick.here[0].field, pick.here[0].topic) : null
  const toggle = (id: FieldId) =>
    setOpened((now) => {
      const next = new Set(now)
      if (!next.delete(id)) next.add(id)
      return next
    })
  const choose = (row: Row) => !busy && !row.disabled && onChoose(row.target)

  const title = many ? text('ziel.ask_many', { count: pick.items.length }) : text('ziel.ask', { title: pick.title })
  return (
    <div className={`wohin${handy ? ' blatt' : ''}`} onClick={(e) => e.target === e.currentTarget && onCancel()}>
      <section className="wohin-box" role="dialog" aria-modal="true" aria-labelledby="wohin-titel" onKeyDown={(e) => e.key === 'Escape' && (e.stopPropagation(), onCancel())}>
        <h2 id="wohin-titel">{title}</h2>
        {place && !many && <p className="wohin-hier">{text('ziel.is_in', { place })}</p>}
        <div className="wohin-scroll">
          <label className="wohin-suche">
            <span>{text('ziel.label')}</span>
            <input
              ref={input}
              type="search"
              value={filter}
              enterKeyHint="go"
              autoComplete="off"
              onChange={(e) => setFilter(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault()
                  if (live.length === 1) choose(live[0])
                }
              }}
            />
          </label>
          {bestRow && !typed && (
            <div className="wohin-vorschlag">
              <span>{text('ziel.suggestion')}</span>
              <button type="button" className="wohin-zeile" disabled={busy} onClick={() => choose(bestRow)}>
                <b>{bestRow.label}</b>
                {bestRow.note && <small>{bestRow.note}</small>}
              </button>
            </div>
          )}
          {blocks.map(({ field, rows }) => {
            const open = !!typed || opened.has(field.id)
            return (
              <div className="wohin-feld" key={field.id} style={tone(field, dark)}>
                <button type="button" className="wohin-kopf" aria-expanded={open} onClick={() => toggle(field.id)}>
                  <b>{field.name}</b>
                  <span aria-hidden="true">{open ? '–' : '+'}</span>
                </button>
                {open && (
                  <ul>
                    {rows.map((row) => (
                      <li key={row.key}>
                        <button type="button" className="wohin-zeile" disabled={busy || row.disabled} onClick={() => choose(row)}>
                          <span>{row.label}</span>
                          {row.disabled && <small>{text('ziel.is_here')}</small>}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )
          })}
        </div>
        {error && <p className="wohin-fehler" role="alert">{error}</p>}
        <div className="wohin-tun">
          {onLater && (
            <button type="button" disabled={busy} onClick={onLater}>
              {text('ziel.later')}
            </button>
          )}
          <button type="button" onClick={onCancel}>
            {text('ziel.cancel')}
          </button>
        </div>
      </section>
    </div>
  )
}

