// Inhalt eines geöffneten Felds: Feld mit Themen und Einträgen, oder ein einzelner Eintrag.
import { useEffect, useMemo, useState, type CSSProperties } from 'react'
import type { EntryDetail, EntryLink, EntrySummary, EntryTitle, Field, Page, Topic } from '../api-typen.ts'
import { errorText } from '../kern/api.ts'
import Aendern from '../bearbeiten/Aendern.tsx'
import Themen from '../bearbeiten/Themen.tsx'
import { useZiehen, type Fracht, type Ziel } from '../bearbeiten/Ziehen.tsx'
import Werkzeug from '../bearbeiten/Werkzeug.tsx'
import { useKeyboardInset } from '../kern/tastatur.ts'
import { useNeu } from '../kern/kontext.ts'
import { useBereich } from '../kern/bereich.ts'
import { BODY_FONTS, HEADING_FONTS } from '../kern/schriften.ts'
import { useMeasure } from '../felder/messen.ts'
import { currentLocale, text } from '../texte/index.ts'
import { Body, plain, type TextContext } from './text.tsx'
import { useLoad } from './laden.ts'
import { Vorschlag, type LooseActions } from './Lose.tsx'
import Meldung, { type NoticeActions } from './Meldung.tsx'
import { BASE, navigate } from '../kern/router.ts'
import { START, type Notice, type Route } from './route.ts'
import WegeKnopf from '../code/WegeKnopf.tsx'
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
  /** Feld im Fächer unter dem Zeiger; nur auf Feldseiten, für das Ziehen. */
  fieldAtPoint?: (x: number, y: number) => string | null
}

const date = (ts: number) => new Date(ts).toLocaleDateString(currentLocale(), { day: 'numeric', month: 'long' })

export default function OffeneSeite(props: Props) {
  if (props.route.entry) return <EintragSeite key={`${props.route.entry.kind}/${props.route.entry.id}`} {...props} />
  return props.field && <FeldSeite {...props} field={props.field} />
}

/** Überschrift, deren Tinte an der linken Kante steht: größte Schrift bis `cap`, bei der die Zeile (`wrap`: das längste Wort) in `max` passt. */
function useHeading(value: string, max: number, cap: number, wrap = false): CSSProperties {
  const { ui } = useNeu()
  const heading = HEADING_FONTS[ui.fonts.heading] ?? HEADING_FONTS.heros
  const body = BODY_FONTS[ui.fonts.body] ?? BODY_FONTS.atkinson
  const measure = useMeasure(heading.family, body.family)
  const inked = (t: string) => {
    const side = measure.bearings?.(t)
    return (measure.name(t) - (side ? side.left + side.right : 0)) / 100
  }
  const width = Math.max(0, ...(wrap ? value.split(/\s+/) : [value]).map(inked))
  const fontSize = Math.max(24, Math.min(cap, width > 0 ? max / width : cap))
  return { fontSize, marginLeft: -((measure.bearings?.(value).left ?? 0) * fontSize) / 100 }
}

/** Bis zehn in Worten: „zwei neu“. */
const inWords = (n: number) => text('eintrag.numbers').split(' ')[n] ?? String(n)

// ---------- Feld ----------

function FeldSeite({ field, fields, route, go, size, compact, scale, notice, actions, loose, onRead, fieldAtPoint }: Props & { field: Field }) {
  const { api } = useNeu()
  // Mehrere Einträge auf einmal: Auswahl, dann „Verschieben“.
  const [selecting, setSelecting] = useState(false)
  const [picked, setPicked] = useState<Set<string>>(new Set())
  const topic = field.topics.find((t) => t.id === route.topic) ?? null
  const { data, error } = useLoad<Page<EntrySummary>>(
    () => api.entries({ field: field.id, topic: topic?.id, limit: 100 }),
    `${field.id}/${topic?.id ?? ''}`,
    // Neue Zahlen heißt: Es kam etwas dazu, ging weg oder wurde gelesen.
    field.entries * 1000 + field.new_entries,
  )
  const title = topic?.name ?? field.name
  const heading = useHeading(title, compact ? size.width - 36 * scale : Math.min(size.width * 0.59, 940 * scale), (compact ? (topic ? 76 : 104) : topic ? 150 : 212) * scale)
  const count = topic ? topic.entries : field.entries
  const fresh = topic ? topic.new_entries : field.new_entries
  // Ziehen zum Verschieben: Einträge auf ein Thema oder ein Feld im Fächer, Themen auf ein anderes Thema oder Feld.
  const [ask, setAsk] = useState<{ from: Topic; into: Topic } | null>(null)
  const [dragError, setDragError] = useState<string | null>(null)
  const drag = useZiehen({
    at: (x, y) => {
      const el = document.elementsFromPoint(x, y).find((n): n is HTMLElement => n instanceof HTMLElement && !!n.dataset.dropTopic)
      const topicHit = el && field.topics.find((t) => t.id === el.dataset.dropTopic)
      if (topicHit) return { kind: 'topic', topic: topicHit }
      const id = fieldAtPoint?.(x, y)
      const f = id ? fields.find((g) => g.id === id) : null
      return f ? { kind: 'field', field: f } : null
    },
    describe: (z: Ziel) => text('ziehen.to', { name: z.kind === 'topic' ? z.topic.name : z.field.name }),
    onDrop: async (fracht: Fracht, ziel: Ziel) => {
      setDragError(null)
      if (fracht.kind === 'entries') {
        if (ziel.kind === 'field') return loose.move(fracht.items, ziel.field.id)
        const todo = fracht.items.filter((e) => e.placement?.topic?.id !== ziel.topic.id)
        if (todo.length) loose.assign(todo.map((e) => ({ kind: e.kind, id: e.id, version: e.version, target: { topic: ziel.topic.id } })))
        return
      }
      if (ziel.kind === 'topic') {
        if (ziel.topic.id !== fracht.topic.id) setAsk({ from: fracht.topic, into: ziel.topic })
        return
      }
      try {
        await api.updateTopic(fracht.topic.id, { field: ziel.field.id, version: fracht.topic.version })
        onRead()
        go({ field: ziel.field.id, topic: fracht.topic.id, entry: null })
      } catch (e) {
        setDragError(errorText(text('thema.failed'), e))
      }
    },
  })
  const pull = (e: EntrySummary): Fracht => {
    const items = selecting && picked.has(e.id) ? entriesAll.filter((x) => picked.has(x.id)) : [e]
    return { kind: 'entries', items, label: items.length > 1 ? text('eintrag.count_other', { count: items.length }) : e.title }
  }
  const open = (e: EntrySummary) => {
    if (drag.wasDragged()) return
    if (!selecting) return go({ ...route, entry: { kind: e.kind, id: e.id } })
    const next = new Set(picked)
    if (!next.delete(e.id)) next.add(e.id)
    setPicked(next)
  }
  const marked = (e: EntrySummary) => (selecting ? picked.has(e.id) : undefined)
  // Was gerade gespeichert wurde, steht oben und weiß, bis man weitergeht.
  const saved = notice?.kind === 'saved' ? notice.entry.id : null
  const items = (data?.items ?? []).map((e) => (e.id === saved ? { ...e, is_new: true } : e)).sort((a, b) => Number(b.id === saved) - Number(a.id === saved))
  const entriesAll = items
  const fresher = items.filter((e) => e.is_new)
  // Ersetztes steht zuletzt.
  const rest = items.filter((e) => !e.is_new).sort((a, b) => Number(a.expired) - Number(b.expired))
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
        <h1 style={heading}>{title}</h1>
        <p className={`stat${notice ? ' da' : ''}`}>
          {notice ? <Meldung notice={notice} fields={fields} field={field.id} actions={actions} /> : text('eintrag.stat', {
            entries: text(count === 1 ? 'eintrag.count_one' : 'eintrag.count_other', { count }),
            fresh: fresh ? text('eintrag.fresh', { count: inWords(fresh) }) : text('eintrag.all_read'),
          })}
        </p>
      </div>
      <Themen field={field} fields={fields} topic={topic} go={go} onChanged={onRead} />
      {ask && (
        <div className="konfrage" role="alertdialog" aria-label={text('thema.merge')}>
          <p>{text('ziehen.merge_ask', { from: ask.from.name, into: ask.into.name })}</p>
          <button
            type="button"
            autoFocus
            onClick={async () => {
              const pair = ask
              setAsk(null)
              try {
                await api.mergeTopic(pair.from.id, { into: pair.into.id, version: pair.from.version })
                onRead()
                go({ field: pair.into.field, topic: pair.into.id, entry: null })
              } catch (e) {
                setDragError(errorText(text('thema.failed'), e))
              }
            }}
          >
            {text('ziehen.merge_yes')}
          </button>
          <button type="button" onClick={() => setAsk(null)}>
            {text('ziehen.merge_no')}
          </button>
        </div>
      )}
      {dragError && <p role="alert">{dragError}</p>}
      {drag.ghost}
      {topic && <WegeKnopf name={topic.name} />}
      <a className="papierkorb-link" href={`${BASE}/papierkorb`} onClick={(e) => { e.preventDefault(); navigate('papierkorb') }}>{text('papierkorb.link')}</a>
      <div className="spalten">
        <nav className="themen" aria-label={text('eintrag.topics')}>
          {field.topics.map((t) => (
            <button
              key={t.id}
              type="button"
              data-drop-topic={t.id}
              data-over={drag.over?.kind === 'topic' && drag.over.topic.id === t.id ? '' : undefined}
              aria-current={t.id === topic?.id ? 'true' : undefined}
              onPointerDown={(ev) => drag.begin(ev, { kind: 'topic', topic: t, label: t.name })}
              onClick={() => !drag.wasDragged() && go({ ...route, topic: t.id === topic?.id ? null : t.id })}
            >
              {t.name}
              <small>{t.entries}</small>
            </button>
          ))}
        </nav>
        <div className="eintraege">
          {items.length > 0 && (
            <div className="auswahl">
              {selecting ? (
                <>
                  <span className="zahl" role="status">
                    {text('bearbeiten.selected', { count: picked.size })}
                  </span>
                  <button type="button" disabled={!picked.size} onClick={() => loose.move(items.filter((e) => picked.has(e.id)), field.id)}>
                    {text('bearbeiten.move')}
                  </button>
                  <button type="button" onClick={() => setPicked(new Set(items.map((e) => e.id)))}>
                    {text('bearbeiten.select_all')}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setSelecting(false)
                      setPicked(new Set())
                    }}
                  >
                    {text('bearbeiten.select_done')}
                  </button>
                </>
              ) : (
                <button type="button" onClick={() => setSelecting(true)}>
                  {text('bearbeiten.select')}
                </button>
              )}
            </div>
          )}
          {error ? (
            <p role="alert">{errorText(text('kern.load'), error)}</p>
          ) : !data ? (
            <p className="leise">{text('kern.loading')}</p>
          ) : items.length === 0 ? (
            <p className="leise">{text('eintrag.empty')}</p>
          ) : (
            <>
              {lead.map((e, i) => (
                <Karte key={e.id} e={e} kind={i ? 'mittel' : 'gross'} onOpen={open} marked={marked(e)} onDown={(ev) => drag.begin(ev, pull(e))} />
              ))}
              <div className="klein">
                {others.map((e) => (
                  <Karte key={e.id} e={e} kind="klein" onOpen={open} marked={marked(e)} onDown={(ev) => drag.begin(ev, pull(e))} />
                ))}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  )
}

function Karte({ e, kind, onOpen, marked, onDown }: { e: EntrySummary; kind: 'gross' | 'mittel' | 'klein'; onOpen: (e: EntrySummary) => void; marked?: boolean; onDown?: (ev: React.PointerEvent) => void }) {
  const body = plain(e.preview)
  return (
    <button type="button" className={`karte ${kind}${e.is_new ? ' neu' : ''}${e.expired ? ' alt' : ''}`} aria-pressed={marked} onPointerDown={onDown} onClick={() => onOpen(e)}>
      <span>
        <b>
          {e.title}
          {body && !/[.!?]$/.test(e.title) ? (/^\p{Ll}/u.test(body) ? ':' : '.') : ''}
        </b>
        {e.is_new && <span className="nur-lesen"> ({text('eintrag.new')})</span>}
        {body && ` ${short(body, kind === 'gross' ? 320 : 220)}`}
        {e.expired && ` ${text('eintrag.expired')}`}
      </span>
    </button>
  )
}

const short = (value: string, limit: number) => (value.length > limit ? `${value.slice(0, limit).replace(/\s+\S*$/, '')} …` : value)

// ---------- Eintrag ----------

function EintragSeite({ field, fields, route, go, size, compact, scale, onRead, notice, actions, loose, busy }: Props) {
  useKeyboardInset()
  const { api, dark } = useNeu()
  const nurLesen = useBereich().nurLesen
  const ref = route.entry!
  // `again` zählt, wenn der Eintrag sich geändert hat (gespeichert, gesperrt, Fassung wiederhergestellt).
  const [again, setAgain] = useState(0)
  const [editing, setEditing] = useState(false)
  const { data, error } = useLoad<EntryDetail>(() => api.entry(ref.kind, ref.id), `${ref.kind}/${ref.id}`, `${notice?.kind ?? ''}/${again}`)
  const topic = data?.placement?.topic ?? null
  const title = data?.title ?? ''
  // Kurze Titel stehen wie ein Thema da, lange brechen um und sind kleiner.
  const brief = title.length < 16
  const long = title.length > 34
  const heading = useHeading(
    title,
    compact ? size.width - 38 * scale : brief ? Math.min(size.width * 0.59, 940 * scale) : size.width * 0.6,
    (brief ? (compact ? 76 : 150) : compact ? (long ? 42 * 0.8 : 54 * 0.84) : long ? 84 * 0.8 : 112 * 0.84) * scale,
    !brief,
  )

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
      styleOf: (id) => {
        const tones = fields.find((f) => f.id === id)?.tones
        return tones && { background: dark ? tones.evening : tones.day, color: dark ? tones.text_evening : tones.text_day }
      },
      onLink: (l: EntryLink) => go({ field: l.field, topic: null, entry: { kind: l.kind, id: l.id }, loose: l.field === null }),
    }),
    [data, fields, go, dark],
  )

  if (error) return <div className="seitenkopf"><p role="alert">{errorText(text('kern.load'), error)}</p></div>
  if (!data) return <div className="seitenkopf"><p className="leise">{text('kern.loading')}</p></div>
  // Beide liegen im selben Feld, solange der Server nichts anderes sagt.
  const openTitle = (t: EntryTitle) => go({ field: field?.id ?? null, topic: null, entry: { kind: t.kind, id: t.id }, loose: !field })
  // Was schon als „Ersetzt“ dasteht, nicht noch einmal nennen.
  const links = data.links.filter((l) => l.id !== data.replaces?.id && l.id !== data.replaced_by?.id)
  const who =
    data.author.kind === 'agent'
      ? text('eintrag.by_agent', { name: data.author.name ?? 'Agent', date: date(data.created_at) })
      : data.author.kind === 'import'
        ? text('eintrag.by_import', { date: date(data.created_at) })
        : data.author.name
          ? text('eintrag.by_member', { name: data.author.name, date: date(data.created_at) })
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
      <h1 className={`titel${brief ? ' kurz' : ''}${data.expired ? ' alt' : ''}`} style={heading}>
        {data.title}
      </h1>
      {!data.placement && !nurLesen && (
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
        <div className="leib">
          {data.expired && (
            <p className="ersetzt">
              {data.replaced_by ? <Titled source="eintrag.replaced_by" entry={data.replaced_by} onOpen={openTitle} /> : text('eintrag.expired')}
            </p>
          )}
          {editing ? (
            <Aendern
              paint={field ? ctx.styleOf(field.id) : undefined}
              entry={data}
              preview={(value) => <Body source={value} ctx={ctx} />}
              onDone={(changed) => {
                setEditing(false)
                if (changed) {
                  setAgain(again + 1)
                  onRead()
                }
              }}
            />
          ) : (
            <div className={data.expired ? 'alt' : undefined}>
              <Body source={data.text} ctx={ctx} />
            </div>
          )}
        </div>
        <aside className="rand">
          <p>{who}</p>
          <Werkzeug paint={field ? ctx.styleOf(field.id) : undefined} entry={data} editing={editing} onEdit={() => setEditing(true)} onMove={() => loose.move([data], field?.id ?? null)} onDeleted={() => { onRead(); go(field ? { field: field.id, topic: null, entry: null } : { ...START, loose: true }) }} onChanged={() => setAgain(again + 1)} />
          {data.replaces && (
            <p>
              <Titled source="eintrag.replaces" entry={data.replaces} onOpen={openTitle} />
            </p>
          )}
          {links.length > 0 && (
            <div className="zusammen">
              <span>{text('eintrag.related')}</span>
              {links.map((l) => {
                const style = l.field !== ctx.field && l.field ? ctx.styleOf(l.field) : undefined
                return (
                  <button key={l.id} type="button" className={`verweis${style ? '' : ' hier'}`} style={style} onClick={() => ctx.onLink(l)}>
                    {l.title}
                  </button>
                )
              })}
            </div>
          )}
        </aside>
      </div>
    </div>
  )
}

/** Satz mit dem Titel eines anderen Eintrags als Knopf. */
function Titled({ source, entry, onOpen }: { source: 'eintrag.replaced_by' | 'eintrag.replaces'; entry: EntryTitle; onOpen: (e: EntryTitle) => void }) {
  const [before, after] = text(source, { title: '\u0000' }).split('\u0000')
  return (
    <>
      {before}
      <button type="button" className="verweis hier" onClick={() => onOpen(entry)}>
        {entry.title}
      </button>
      {after}
    </>
  )
}
