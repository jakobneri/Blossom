import { useEffect, useState } from 'react'
import { api, formatTime, type Stats, type Timing } from '../api.ts'
import { Columns, Line, type Point } from '../components/Charts.tsx'
import { getDateLocale, useI18n, type Locale } from '../i18n.tsx'

// Serienfarben, gegen die Kartenfläche (--bg-2) geprüft.
const NOTES = '#e0689a'
const KNOWLEDGE = '#4a97e0'

const num = (v: number, digits = 0, locale?: Locale) =>
  v.toLocaleString(getDateLocale(locale), { maximumFractionDigits: digits })
const pct = (v: number, locale?: Locale) => `${num(v * 100, 1, locale)} %`
const ms = (v: number, locale?: Locale) =>
  v >= 1000 ? `${num(v / 1000, 2, locale)} s` : `${num(v, v < 10 ? 1 : 0, locale)} ms`
const DAY = 86_400_000
const dayLabel = (ts: number, locale?: Locale) =>
  new Date(ts).toLocaleDateString(getDateLocale(locale), { day: '2-digit', month: '2-digit' })
const mb = (b?: number | null, locale?: Locale) => (b == null ? '–' : `${num(b / 1048576, 1, locale)} MB`)

export default function StatsView() {
  const { t } = useI18n()
  const [days, setDays] = useState(7)
  const [result, setResult] = useState<{ days: number; stats?: Stats; error?: string } | null>(null)
  const ranges = [
    { days: 1, label: t('stats.range24h') },
    { days: 7, label: t('stats.range7d') },
    { days: 30, label: t('stats.range30d') },
  ]
  useEffect(() => {
    api
      .stats(days)
      .then((stats) => setResult({ days, stats }))
      .catch((e: unknown) => setResult({ days, error: e instanceof Error ? e.message : String(e) }))
  }, [days])
  const loading = !result || result.days !== days
  return (
    <section className="page stats">
      <header className="page-head">
        <h2>{t('stats.title')}</h2>
        <div className="tabs" role="group" aria-label={t('stats.rangeAria')}>
          {ranges.map((r) => (
            <button key={r.days} className={r.days === days ? 'active' : ''} aria-pressed={r.days === days} onClick={() => setDays(r.days)}>
              {r.label}
            </button>
          ))}
        </div>
      </header>
      {loading && <p className="muted">{t('common.loading')}</p>}
      {!loading && result.error && <p className="error">{result.error}</p>}
      {!loading && result.stats && <Report s={result.stats} />}
    </section>
  )
}

function Report({ s }: { s: Stats }) {
  const { locale, dateLocale, t } = useI18n()
  const hourly = s.days === 1
  const label = (ts: number) =>
    hourly ? new Date(ts).toLocaleTimeString(dateLocale, { hour: '2-digit', minute: '2-digit' }) : dayLabel(ts, locale)
  const timeline: Point[] = s.timeline.map((b) => ({ label: label(b.ts), values: b.requests ? { requests: b.requests, p95: b.p95_ms } : { requests: 0 } }))
  // Tage ohne neue Einträge fehlen in per_day: mit Nullen auffüllen.
  const created = new Map(s.growth.per_day.map((d) => [d.day, d]))
  const growth: Point[] = []
  for (let day = Math.floor(s.since / DAY) * DAY; day <= s.generated_at; day += DAY) {
    const d = created.get(day)
    growth.push({ label: dayLabel(day, locale), values: { notes: d?.notes ?? 0, knowledge: d?.knowledge ?? 0 } })
  }
  const o = s.overview
  return (
    <>
      {!s.enabled && (
        <p className="card muted">
          {t('stats.disabledNote')}
        </p>
      )}

      <div className="tiles">
        <Tile label={t('stats.requests')} value={num(o.requests, 0, locale)} />
        <Tile label={t('stats.errorRate')} value={o.requests ? pct(o.errors / o.requests, locale) : '–'} warn={o.requests > 0 && o.errors / o.requests > 0.05} />
        <Tile label={t('stats.p50')} value={ms(o.p50_ms, locale)} />
        <Tile label={t('stats.p95')} value={ms(o.p95_ms, locale)} />
        <Tile label={t('stats.mcpCalls')} value={num(o.mcp_calls, 0, locale)} />
        <Tile label={t('stats.searches')} value={num(o.searches, 0, locale)} />
      </div>

      <section className="card">
        <h3>{t('stats.timeline')}</h3>
        <div className="chart-grid">
          <Columns title={hourly ? t('stats.reqPerHour') : t('stats.reqPerDay')} series={[{ key: 'requests', label: t('stats.requests'), color: NOTES }]} data={timeline} />
          <Line title={t('stats.p95')} series={{ key: 'p95', label: 'p95', color: NOTES }} data={timeline} unit=" ms" />
        </div>
      </section>

      <section className="card">
        <h3>{t('stats.searchHeading')}</h3>
        <div className="tiles">
          <Tile label={t('stats.searches')} value={num(s.search.count, 0, locale)} />
          <Tile label={t('stats.avgQueryLen')} value={t('stats.charsUnit', { n: num(s.search.avg_query_chars, 1, locale) })} />
          <Tile label={t('stats.avgHits')} value={num(s.search.avg_hits, 1, locale)} />
          <Tile label={t('stats.zeroHits')} value={s.search.count ? pct(s.search.zero_hit_rate, locale) : '–'} />
          <Tile
            label={t('stats.vectorsHelped')}
            value={s.search.with_vectors ? pct(s.search.vector_help_rate, locale) : '–'}
            hint={s.search.with_vectors ? t('stats.vectorsHelpedHint', { n: num(s.search.with_vectors, 0, locale) }) : t('stats.vectorsNoneHint')}
          />
          <Tile label={t('stats.durationP50P95')} value={`${ms(s.search.p50_ms, locale)} / ${ms(s.search.p95_ms, locale)}`} />
        </div>
        <div className="split">
          <QueryList title={t('stats.topQueries')} items={s.search.top} />
          <QueryList title={t('stats.zeroQueries')} items={s.search.zero_hits} />
        </div>
        {s.search.recent.length > 0 && (
          <details>
            <summary>{t('stats.recentSearches')}</summary>
            <table>
              <thead>
                <tr>
                  <th>{t('stats.colTime')}</th>
                  <th>{t('stats.colQuery')}</th>
                  <th>{t('stats.colHits')}</th>
                  <th>{t('stats.colVectorOnly')}</th>
                  <th>{t('stats.colDuration')}</th>
                  <th>{t('stats.colClient')}</th>
                </tr>
              </thead>
              <tbody>
                {s.search.recent.map((q, i) => (
                  <tr key={i}>
                    <td>{formatTime(q.ts, locale)}</td>
                    <td>{q.text}</td>
                    <td>{q.hits}</td>
                    <td>{q.vector_hits < 0 ? '–' : q.vector_hits}</td>
                    <td>{ms(q.ms, locale)}</td>
                    <td>{q.client}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </details>
        )}
      </section>

      <section className="card">
        <h3>{t('stats.embeddings')}</h3>
        <div className="tiles">
          <Tile
            label={t('stats.model')}
            value={{
              disabled: t('stats.modelDisabled'),
              unloaded: t('stats.modelUnloaded'),
              loaded: t('stats.modelLoaded'),
              failed: t('stats.modelFailed'),
            }[s.embed.state] ?? s.embed.state}
          />
          <Tile label={t('stats.loads')} value={num(s.embed.loads, 0, locale)} hint={s.embed.load_failures ? t('stats.loadFailures', { n: s.embed.load_failures }) : undefined} warn={s.embed.load_failures > 0} />
          <Tile label={t('stats.avgLoadTime')} value={s.embed.loads ? ms(s.embed.avg_load_ms, locale) : '–'} />
          <Tile label={t('stats.ramMax')} value={mb(s.embed.max_rss_bytes, locale)} />
          <Tile label={t('stats.ramAfterUnload')} value={mb(s.embed.last_unload_rss_bytes, locale)} />
          <Tile label={t('stats.chunksEmbedded')} value={num(s.embed.chunks, 0, locale)} hint={s.embed.chunks ? t('stats.perChunk', { ms: ms(s.embed.ms_per_chunk, locale) }) : undefined} />
          <Tile
            label={t('stats.dupsPrevented')}
            value={num(s.embed.duplicates_prevented, 0, locale)}
            hint={
              s.embed.duplicate_checks
                ? t('stats.dupChecksHint', { byEmbed: num(s.embed.duplicates_by_embedding, 0, locale), checks: num(s.embed.duplicate_checks, 0, locale) })
                : t('stats.dupNoNewKnowledge')
            }
          />
          {s.embed.coverage && (
            <Tile label={t('stats.coverage')} value={s.embed.coverage[1] ? pct(s.embed.coverage[0] / s.embed.coverage[1], locale) : '–'} hint={`${num(s.embed.coverage[0], 0, locale)} / ${num(s.embed.coverage[1], 0, locale)}`} />
          )}
        </div>
      </section>

      <section className="card">
        <h3>{t('stats.endpoints')}</h3>
        <TimingTable rows={s.endpoints} empty={t('stats.noRequestsInRange')} />
      </section>

      <section className="card">
        <h3>{t('stats.mcpTools')}</h3>
        <TimingTable rows={s.tools} empty={t('stats.noToolsInRange')} />
      </section>

      <section className="card">
        <h3>{t('stats.clients')}</h3>
        {s.clients.length === 0 ? (
          <p className="muted">{t('stats.noClientActivity')}</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>{t('settings.colName')}</th>
                <th className="num">{t('stats.requests')}</th>
                <th className="num">{t('stats.colMcp')}</th>
                <th className="num">{t('stats.searches')}</th>
                <th className="num">{t('stats.colErrors')}</th>
                <th>{t('stats.colLast')}</th>
              </tr>
            </thead>
            <tbody>
              {s.clients.map((c, i) => (
                <tr key={c.client_id ?? `web-${i}`}>
                  <td>{c.name}</td>
                  <td className="num">{num(c.requests, 0, locale)}</td>
                  <td className="num">{num(c.mcp_calls, 0, locale)}</td>
                  <td className="num">{num(c.searches, 0, locale)}</td>
                  <td className="num">{num(c.errors, 0, locale)}</td>
                  <td>{formatTime(c.last_seen, locale)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section className="card">
        <h3>{t('stats.growth')}</h3>
        <div className="tiles">
          <Tile label={t('stats.corpusNotes')} value={num(s.growth.notes, 0, locale)} />
          <Tile label={t('stats.corpusKnowledge')} value={num(s.growth.knowledge, 0, locale)} />
          <Tile label={t('stats.corpusEntities')} value={num(s.growth.entities, 0, locale)} />
          <Tile label={t('stats.corpusLinks')} value={num(s.growth.edges, 0, locale)} />
        </div>
        {growth.length > 0 && (
          <Columns
            title={t('stats.growthPerDay')}
            series={[
              { key: 'notes', label: t('stats.corpusNotes'), color: NOTES },
              { key: 'knowledge', label: t('stats.corpusKnowledge'), color: KNOWLEDGE },
            ]}
            data={growth}
          />
        )}
      </section>

      {s.history.length > 0 && (
        <section className="card">
          <h3>{t('stats.olderDays')}</h3>
          <Columns
            title={t('stats.reqPerDay')}
            series={[{ key: 'requests', label: t('stats.requests'), color: NOTES }]}
            data={s.history.map((d) => ({ label: dayLabel(d.day, locale), values: { requests: d.requests } }))}
          />
        </section>
      )}

      <p className="muted small">{t('stats.generatedAt', { time: formatTime(s.generated_at, locale) })}</p>
    </>
  )
}

function Tile({ label, value, hint, warn }: { label: string; value: string; hint?: string; warn?: boolean }) {
  return (
    <div className={`tile${warn ? ' warn' : ''}`}>
      <span className="tile-label">{label}</span>
      <span className="tile-value">{value}</span>
      {hint && <span className="tile-hint">{hint}</span>}
    </div>
  )
}

function QueryList({ title, items }: { title: string; items: { text: string; count: number }[] }) {
  const { t } = useI18n()
  return (
    <div>
      <h4>{title}</h4>
      {items.length === 0 ? (
        <p className="muted">{t('stats.noQueries')}</p>
      ) : (
        <ol className="queries">
          {items.map((q) => (
            <li key={q.text}>
              <span>{q.text}</span>
              <span className="muted">{q.count}×</span>
            </li>
          ))}
        </ol>
      )}
    </div>
  )
}

function TimingTable({ rows, empty }: { rows: Timing[]; empty: string }) {
  const { locale, t } = useI18n()
  if (rows.length === 0) return <p className="muted">{empty}</p>
  return (
    <table>
      <thead>
        <tr>
          <th>{t('settings.colName')}</th>
          <th className="num">{t('stats.colCalls')}</th>
          <th className="num">{t('stats.colErrors')}</th>
          <th className="num">{t('stats.opP50')}</th>
          <th className="num">{t('stats.opP95')}</th>
          <th className="num">{t('stats.colMax')}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.name}>
            <td className="mono">{r.name}</td>
            <td className="num">{num(r.count, 0, locale)}</td>
            <td className={`num${r.errors ? ' warn' : ''}`}>{num(r.errors, 0, locale)}</td>
            <td className="num">{ms(r.p50_ms, locale)}</td>
            <td className="num">{ms(r.p95_ms, locale)}</td>
            <td className="num">{ms(r.max_ms, locale)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
