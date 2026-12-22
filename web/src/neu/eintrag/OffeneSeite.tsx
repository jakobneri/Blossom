// Inhalt eines geöffneten Felds: Feld mit Themen und Einträgen, oder ein einzelner Eintrag.
import { useEffect, useMemo } from 'react'
import type { EntryDetail, EntryLink, EntrySummary, Field, Page } from '../api-typen.ts'
import { errorText } from '../kern/api.ts'
import { useNeu } from '../kern/kontext.ts'
import { BODY_FONTS, HEADING_FONTS } from '../kern/schriften.ts'
import { useMeasure } from '../felder/messen.ts'
import { currentLocale, text } from '../texte/index.ts'
import { Body, Inline, plain, type TextContext } from './text.tsx'
import { useLoad } from './laden.ts'
import { Vorschlag, type LooseActions } from './Lose.tsx'
import Meldung, { type NoticeActions } from './Meldung.tsx'
import { START, type Notice, type Route } from './route.ts'
import './seiten.css'

interface Props {
  /** `null`: ein Eintrag, der nicht zugeordnet ist. */
  field: Field | null
  fields: Field[]
  route: Route
  go: (route: Route) => void
  size: { width: number; height: number }
  compact: boolean
  scale: number
  onRead: () => void
  notice: Notice | null
  actions: NoticeActions
  loose: LooseActions
  busy: boolean
}

const date = (ts: number) => new Date(ts).toLocaleDateString(currentLocale(), { day: 'numeric', month: 'long' })

export default function OffeneSeite(props: Props) {
  if (props.route.entry) return <EintragSeite {...props} />
  return props.field && <FeldSeite {...props} field={props.field} />
}

/** Größte Schrift bis `cap`, bei der die Zeile (`wrap` false) oder das längste Wort in `max` passt. */
function useHeadingFit(value: string, max: number, cap: number, wrap = false) {
  const { ui } = useNeu()
  const heading = HEADING_FONTS[ui.fonts.heading] ?? HEADING_FONTS.heros
  const body = BODY_FONTS[ui.fonts.body] ?? BODY_FONTS.atkinson
  const measure = useMeasure(heading.family, body.family)
  const width = wrap ? Math.max(0, ...value.split(/\s+/).map((w) => measure.name(w) / 100)) : measure.name(value) / 100
  return Math.max(24, Math.min(cap, width > 0 ? max / width : cap))
}

// ---------- Feld ----------

function FeldSeite({ field, fields, route, go, size, compact, scale, notice, actions }: Props & { field: Field }) {
  const { api } = useNeu()
  const topic = field.topics.find((t) => t.id === route.topic) ?? null
  const { data, error } = useLoad<Page<EntrySummary>>(
    () => api.entries({ field: field.id, topic: topic?.id, limit: 100 }),
    `${field.id}/${topic?.id ?? ''}`,
    // Neue Zahlen heißt: Es kam etwas dazu, ging weg oder wurde gelesen.
    field.entries * 1000 + field.new_entries,
  )
  const title = topic?.name ?? field.name
  const fs = useHeadingFit(title, compact ? size.width - 36 : Math.min(size.width * 0.59, 940 * scale), compact ? 120 * scale : 250 * scale)
  const count = topic ? topic.entries : field.entries
  const fresh = topic ? topic.new_entries : field.new_entries
  const open = (e: EntrySummary) => go({ ...route, entry: { kind: e.kind, id: e.id } })
  // Was gerade gespeichert wurde, steht oben und weiß, bis man weitergeht.
  const saved = notice?.kind === 'saved' ? notice.entry.id : null
  const items = (data?.items ?? []).map((e) => (e.id === saved ? { ...e, is_new: true } : e)).sort((a, b) => Number(b.id === saved) - Number(a.id === saved))
  const fresher = items.filter((e) => e.is_new)
  const rest = items.filter((e) => !e.is_new)
  const lead = fresher.length ? fresher : rest.slice(0, 1)
  const others = fresher.length ? rest : rest.slice(1)

  return (
    <div className="seitenkopf">
      {topic && (
        <div className="weg">
          <button type="button" onClick={() => go({ ...route, topic: null })}>
            {field.name}
          </button>
        </div>
      )}
      <div className="kopf">
        <h1 style={{ fontSize: fs }}>{title}</h1>
        <p className={`stat${notice ? ' da' : ''}`}>
          {notice ? <Meldung notice={notice} fields={fields} field={field.id} actions={actions} /> : text('eintrag.stat', {
            entries: text(count === 1 ? 'eintrag.count_one' : 'eintrag.count_other', { count }),
            fresh: fresh ? text('eintrag.fresh', { count: fresh }) : text('eintrag.all_read'),
          })}
        </p>
      </div>
      <div className="spalten">
        <nav className="themen" aria-label={text('eintrag.topics')}>
          {field.topics.map((t) => (
            <button key={t.id} type="button" aria-current={t.id === topic?.id ? 'true' : undefined} onClick={() => go({ ...route, topic: t.id === topic?.id ? null : t.id })}>
              {t.name}
              <small>{t.entries}</small>
            </button>
          ))}
        </nav>
        <div className="eintraege">
          {error ? (
            <p role="alert">{errorText(text('kern.load'), error)}</p>
          ) : !data ? (
            <p className="leise">{text('kern.loading')}</p>
          ) : items.length === 0 ? (
            <p className="leise">{text('eintrag.empty')}</p>
          ) : (
            <>
              {lead.map((e, i) => (
                <Karte key={e.id} e={e} kind={i ? 'mittel' : 'gross'} onOpen={open} />
              ))}
              <div className="klein">
                {others.map((e) => (
                  <Karte key={e.id} e={e} kind="klein" onOpen={open} />
                ))}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  )
}

function Karte({ e, kind, onOpen }: { e: EntrySummary; kind: 'gross' | 'mittel' | 'klein'; onOpen: (e: EntrySummary) => void }) {
  const limit = kind === 'gross' ? 220 : kind === 'mittel' ? 170 : 150
  const body = plain(e.preview)
  return (
    <button type="button" className={`karte ${kind}${e.is_new ? ' neu' : ''}${e.expired ? ' alt' : ''}`} onClick={() => onOpen(e)}>
      <span>
        <b>{e.title}{body && !/[.!?]$/.test(e.title) ? (/^\p{Ll}/u.test(body) ? ':' : '.') : ''}</b>
        {e.is_new && <span className="nur-lesen"> ({text('eintrag.new')})</span>}
        {body ? ` ${body.length > limit ? `${body.slice(0, limit).replace(/\s+\S*$/, '')} …` : body}` : ''}
      </span>
    </button>
  )
}

// ---------- Eintrag ----------

function EintragSeite({ field, fields, route, go, size, compact, scale, onRead, notice, actions, loose, busy }: Props) {
  const { api } = useNeu()
  const ref = route.entry!
  const { data, error } = useLoad<EntryDetail>(() => api.entry(ref.kind, ref.id), `${ref.kind}/${ref.id}`, notice?.kind)
  const topic = data?.placement?.topic ?? null
  const long = (data?.title.length ?? 0) > 34
  const fs = useHeadingFit(data?.title ?? '', compact ? size.width - 38 * scale : size.width * 0.6, (compact ? (long ? 34 : 45) : long ? 67 : 94) * scale, true)

  // Gelesen, sobald der Text zu sehen ist.
  useEffect(() => {
    if (!data || !data.is_new) return
    api.markRead([{ kind: data.kind, id: data.id, version: data.version }]).then(onRead, () => {})
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [data?.id, data?.version])

  const ctx: TextContext = useMemo(
    () => ({
      links: data?.links ?? [],
      field: data?.placement?.field ?? null,
      colorOf: (id) => fields.find((f) => f.id === id)?.tones.day,
      onLink: (l: EntryLink) => go({ field: l.field, topic: null, entry: { kind: l.kind, id: l.id }, loose: l.field === null }),
    }),
    [data, fields, go],
  )

  if (error) return <div className="seitenkopf"><p role="alert">{errorText(text('kern.load'), error)}</p></div>
  if (!data) return <div className="seitenkopf"><p className="leise">{text('kern.loading')}</p></div>
  const who =
    data.author.kind === 'agent'
      ? text('eintrag.by_agent', { name: data.author.name ?? 'Agent', date: date(data.created_at) })
      : data.author.kind === 'import'
        ? text('eintrag.by_import', { date: date(data.created_at) })
        : text('eintrag.by_user', { date: date(data.created_at) })
  return (
    <div className="seitenkopf">
      <div className="weg">
        {field ? (
          <button type="button" onClick={() => go({ field: field.id, topic: null, entry: null })}>
            {field.name}
          </button>
        ) : (
          <button type="button" onClick={() => go({ ...START, loose: true })}>
            {text('lose.title')}
          </button>
        )}
        {field && topic && (
          <button type="button" onClick={() => go({ field: field.id, topic: topic.id, entry: null })}>
            {topic.name}
          </button>
        )}
        {notice && <Meldung notice={notice} fields={fields} field={field?.id ?? null} actions={actions} />}
      </div>
      <h1 className="titel" style={{ fontSize: fs }}>
        {data.title}
      </h1>
      {!data.placement && (
        <div className="lose-ziel">
          {data.suggestion && (
            <Vorschlag
              suggestion={data.suggestion}
              fields={fields}
              disabled={busy}
              onTap={() => loose.assign([{ kind: data.kind, id: data.id, version: data.version, target: data.suggestion!.topic ? { topic: data.suggestion!.topic.id } : { field: data.suggestion!.field } }])}
            />
          )}
          <button type="button" className="mehr" disabled={busy} onClick={() => loose.choose([data])}>
            {text(data.suggestion ? 'suche.elsewhere' : 'lose.where')}
          </button>
        </div>
      )}
      <div className="ein">
        <div className={`leib${data.expired ? ' alt' : ''}`}>
          <Body source={data.text} ctx={ctx} />
        </div>
        <aside className="rand">
          <p>{who}</p>
          {data.replaces && (
            <p>
              <Inline source={`[[${data.replaces.title}]]`} ctx={{ ...ctx, links: [{ ...data.replaces, field: field?.id ?? null, relation: 'links_to' }] }} />
            </p>
          )}
          {data.links.length > 0 && (
            <div className="zusammen">
              <p>{text('eintrag.related')}</p>
              {data.links.map((l) => (
                <button key={l.id} type="button" className="verweis hier" onClick={() => ctx.onLink(l)}>
                  {l.title}
                </button>
              ))}
            </div>
          )}
        </aside>
      </div>
    </div>
  )
}
