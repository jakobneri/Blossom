import { useEffect, useState } from 'react'
import { api, formatTime, type Stats, type Timing } from '../api.ts'
import { Columns, Line, type Point } from '../components/Charts.tsx'

// Serienfarben, gegen die Kartenfläche (--bg-2) geprüft.
const NOTES = '#e0689a'
const KNOWLEDGE = '#4a97e0'

const RANGES = [
  { days: 1, label: '24 Stunden' },
  { days: 7, label: '7 Tage' },
  { days: 30, label: '30 Tage' },
]

const num = (v: number, digits = 0) => v.toLocaleString('de-DE', { maximumFractionDigits: digits })
const pct = (v: number) => `${num(v * 100, 1)} %`
const ms = (v: number) => (v >= 1000 ? `${num(v / 1000, 2)} s` : `${num(v, v < 10 ? 1 : 0)} ms`)
const DAY = 86_400_000
const dayLabel = (ts: number) => new Date(ts).toLocaleDateString('de-DE', { day: '2-digit', month: '2-digit' })
const mb = (b?: number | null) => (b == null ? '–' : `${num(b / 1048576, 1)} MB`)

export default function StatsView() {
  const [days, setDays] = useState(7)
  const [result, setResult] = useState<{ days: number; stats?: Stats; error?: string } | null>(null)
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
        <h2>Statistik</h2>
        <div className="tabs" role="group" aria-label="Zeitraum">
          {RANGES.map((r) => (
            <button key={r.days} className={r.days === days ? 'active' : ''} aria-pressed={r.days === days} onClick={() => setDays(r.days)}>
              {r.label}
            </button>
          ))}
        </div>
      </header>
      {loading && <p className="muted">Lädt …</p>}
      {!loading && result.error && <p className="error">{result.error}</p>}
      {!loading && result.stats && <Report s={result.stats} />}
    </section>
  )
}

function Report({ s }: { s: Stats }) {
  const hourly = s.days === 1
  const label = (ts: number) =>
    hourly ? new Date(ts).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' }) : dayLabel(ts)
  const timeline: Point[] = s.timeline.map((b) => ({ label: label(b.ts), values: b.requests ? { requests: b.requests, p95: b.p95_ms } : { requests: 0 } }))
  // Tage ohne neue Einträge fehlen in per_day: mit Nullen auffüllen.
  const created = new Map(s.growth.per_day.map((d) => [d.day, d]))
  const growth: Point[] = []
  for (let day = Math.floor(s.since / DAY) * DAY; day <= s.generated_at; day += DAY) {
    const d = created.get(day)
    growth.push({ label: dayLabel(day), values: { notes: d?.notes ?? 0, knowledge: d?.knowledge ?? 0 } })
  }
  const o = s.overview
  return (
    <>
      {!s.enabled && (
        <p className="card muted">
          Die Statistik ist in der Server-Config ausgeschaltet (<code>[metrics] enabled = false</code>). Es werden nur Bestandszahlen angezeigt.
        </p>
      )}

      <div className="tiles">
        <Tile label="Anfragen" value={num(o.requests)} />
        <Tile label="Fehlerquote" value={o.requests ? pct(o.errors / o.requests) : '–'} warn={o.requests > 0 && o.errors / o.requests > 0.05} />
        <Tile label="Antwortzeit p50" value={ms(o.p50_ms)} />
        <Tile label="Antwortzeit p95" value={ms(o.p95_ms)} />
        <Tile label="MCP-Aufrufe" value={num(o.mcp_calls)} />
        <Tile label="Suchen" value={num(o.searches)} />
      </div>

      <section className="card">
        <h3>Verlauf</h3>
        <div className="chart-grid">
          <Columns title={hourly ? 'Anfragen pro Stunde' : 'Anfragen pro Tag'} series={[{ key: 'requests', label: 'Anfragen', color: NOTES }]} data={timeline} />
          <Line title="Antwortzeit p95" series={{ key: 'p95', label: 'p95', color: NOTES }} data={timeline} unit=" ms" />
        </div>
      </section>

      <section className="card">
        <h3>Suche</h3>
        <div className="tiles">
          <Tile label="Suchen" value={num(s.search.count)} />
          <Tile label="Ø Länge der Anfrage" value={`${num(s.search.avg_query_chars, 1)} Zeichen`} />
          <Tile label="Ø Treffer" value={num(s.search.avg_hits, 1)} />
          <Tile label="Ohne Treffer" value={s.search.count ? pct(s.search.zero_hit_rate) : '–'} />
          <Tile
            label="Vektoren halfen"
            value={s.search.with_vectors ? pct(s.search.vector_help_rate) : '–'}
            hint={s.search.with_vectors ? `bei ${num(s.search.with_vectors)} Suchen mit Vektoren` : 'noch keine Suche mit Vektoren'}
          />
          <Tile label="Dauer p50 / p95" value={`${ms(s.search.p50_ms)} / ${ms(s.search.p95_ms)}`} />
        </div>
        <div className="split">
          <QueryList title="Häufigste Suchen" items={s.search.top} />
          <QueryList title="Suchen ohne Treffer" items={s.search.zero_hits} />
        </div>
        {s.search.recent.length > 0 && (
          <details>
            <summary>Letzte Suchen</summary>
            <table>
              <thead>
                <tr>
                  <th>Zeit</th>
                  <th>Suche</th>
                  <th>Treffer</th>
                  <th>davon nur Vektor</th>
                  <th>Dauer</th>
                  <th>Client</th>
                </tr>
              </thead>
              <tbody>
                {s.search.recent.map((q, i) => (
                  <tr key={i}>
                    <td>{formatTime(q.ts)}</td>
                    <td>{q.text}</td>
                    <td>{q.hits}</td>
                    <td>{q.vector_hits < 0 ? '–' : q.vector_hits}</td>
                    <td>{ms(q.ms)}</td>
                    <td>{q.client}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </details>
        )}
      </section>

      <section className="card">
        <h3>Embeddings</h3>
        <div className="tiles">
          <Tile label="Modell" value={{ disabled: 'aus', unloaded: 'nicht geladen', loaded: 'geladen', failed: 'Fehler' }[s.embed.state] ?? s.embed.state} />
          <Tile label="Ladevorgänge" value={num(s.embed.loads)} hint={s.embed.load_failures ? `${s.embed.load_failures} fehlgeschlagen` : undefined} warn={s.embed.load_failures > 0} />
          <Tile label="Ø Ladezeit" value={s.embed.loads ? ms(s.embed.avg_load_ms) : '–'} />
          <Tile label="RAM max." value={mb(s.embed.max_rss_bytes)} />
          <Tile label="RAM nach Entladen" value={mb(s.embed.last_unload_rss_bytes)} />
          <Tile label="Abschnitte eingebettet" value={num(s.embed.chunks)} hint={s.embed.chunks ? `${ms(s.embed.ms_per_chunk)} pro Abschnitt` : undefined} />
          <Tile
            label="Dubletten verhindert"
            value={num(s.embed.duplicates_prevented)}
            hint={
              s.embed.duplicate_checks
                ? `${num(s.embed.duplicates_by_embedding)} davon über Embeddings, ${num(s.embed.duplicate_checks)} Prüfungen`
                : 'noch kein neues Agent-Wissen'
            }
          />
          {s.embed.coverage && (
            <Tile label="Abdeckung" value={s.embed.coverage[1] ? pct(s.embed.coverage[0] / s.embed.coverage[1]) : '–'} hint={`${num(s.embed.coverage[0])} / ${num(s.embed.coverage[1])}`} />
          )}
        </div>
      </section>

      <section className="card">
        <h3>Endpunkte</h3>
        <TimingTable rows={s.endpoints} empty="Keine Anfragen im Zeitraum." />
      </section>

      <section className="card">
        <h3>MCP-Tools</h3>
        <TimingTable rows={s.tools} empty="Keine Tool-Aufrufe im Zeitraum." />
      </section>

      <section className="card">
        <h3>Clients</h3>
        {s.clients.length === 0 ? (
          <p className="muted">Keine Aktivität im Zeitraum.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Name</th>
                <th className="num">Anfragen</th>
                <th className="num">MCP</th>
                <th className="num">Suchen</th>
                <th className="num">Fehler</th>
                <th>Zuletzt</th>
              </tr>
            </thead>
            <tbody>
              {s.clients.map((c, i) => (
                <tr key={c.client_id ?? `web-${i}`}>
                  <td>{c.name}</td>
                  <td className="num">{num(c.requests)}</td>
                  <td className="num">{num(c.mcp_calls)}</td>
                  <td className="num">{num(c.searches)}</td>
                  <td className="num">{num(c.errors)}</td>
                  <td>{formatTime(c.last_seen)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section className="card">
        <h3>Wachstum</h3>
        <div className="tiles">
          <Tile label="Notizen" value={num(s.growth.notes)} />
          <Tile label="Agent-Wissen" value={num(s.growth.knowledge)} />
          <Tile label="Entitäten" value={num(s.growth.entities)} />
          <Tile label="Verknüpfungen" value={num(s.growth.edges)} />
        </div>
        {growth.length > 0 && (
          <Columns
            title="Neu angelegt pro Tag"
            series={[
              { key: 'notes', label: 'Notizen', color: NOTES },
              { key: 'knowledge', label: 'Agent-Wissen', color: KNOWLEDGE },
            ]}
            data={growth}
          />
        )}
      </section>

      {s.history.length > 0 && (
        <section className="card">
          <h3>Ältere Tage (verdichtet)</h3>
          <Columns
            title="Anfragen pro Tag"
            series={[{ key: 'requests', label: 'Anfragen', color: NOTES }]}
            data={s.history.map((d) => ({ label: dayLabel(d.day), values: { requests: d.requests } }))}
          />
        </section>
      )}

      <p className="muted small">Stand {formatTime(s.generated_at)}. Neue Messwerte erscheinen nach wenigen Sekunden.</p>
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
  return (
    <div>
      <h4>{title}</h4>
      {items.length === 0 ? (
        <p className="muted">Keine.</p>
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
  if (rows.length === 0) return <p className="muted">{empty}</p>
  return (
    <table>
      <thead>
        <tr>
          <th>Name</th>
          <th className="num">Aufrufe</th>
          <th className="num">Fehler</th>
          <th className="num">p50</th>
          <th className="num">p95</th>
          <th className="num">max.</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.name}>
            <td className="mono">{r.name}</td>
            <td className="num">{num(r.count)}</td>
            <td className={`num${r.errors ? ' warn' : ''}`}>{num(r.errors)}</td>
            <td className="num">{ms(r.p50_ms)}</td>
            <td className="num">{ms(r.p95_ms)}</td>
            <td className="num">{ms(r.max_ms)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
