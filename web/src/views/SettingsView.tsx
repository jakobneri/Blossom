import { useEffect, useMemo, useState } from 'react'
import { api, formatTime, type AuditEntry, type Client, type Health, type MergeSuggestion } from '../api.ts'
import { linkProps } from '../router.ts'
import AppearanceSettings from './AppearanceSettings.tsx'

export default function SettingsView() {
  return (
    <section className="page settings">
      <header className="page-head">
        <h2>Einstellungen</h2>
        <button
          className="button"
          onClick={async () => {
            await api.logout().catch(() => undefined)
            location.href = '/'
          }}
        >
          Abmelden
        </button>
      </header>
      <AppearanceSettings />
      <Status />
      <Clients />
      <Suggestions />
      <Audit />
      <section className="card">
        <h3>Import, Export, LLM</h3>
        <p className="muted">Import und Export kommen mit M6, das optionale LLM-Modul mit Budget mit M7.</p>
      </section>
    </section>
  )
}

function Status() {
  const [h, setH] = useState<Health | null>(null)
  useEffect(() => {
    api.health().then(setH).catch(() => setH(null))
  }, [])
  if (!h) return null
  const model = { disabled: 'aus (nur Volltextsuche)', unloaded: 'bereit, nicht geladen', loaded: 'geladen', failed: 'Fehler beim Laden' }[h.embed_model]
  const [done, total] = h.embedded_chunks ?? [0, 0]
  return (
    <section className="card">
      <h3>Server</h3>
      <dl className="facts">
        <dt>Status</dt>
        <dd className={h.status === 'ok' ? 'ok' : 'warn'}>{h.status === 'ok' ? 'OK' : 'eingeschränkt'}</dd>
        <dt>Version</dt>
        <dd>{h.version}</dd>
        <dt>Läuft seit</dt>
        <dd>{duration(h.uptime_secs)}</dd>
        {h.rss_bytes != null && (
          <>
            <dt>Arbeitsspeicher</dt>
            <dd>{(h.rss_bytes / 1048576).toFixed(1)} MB</dd>
          </>
        )}
        <dt>Embedding-Modell</dt>
        <dd>{model}</dd>
        {h.embed_model !== 'disabled' && (
          <>
            <dt>Vektoren</dt>
            <dd>
              {done} / {total} Abschnitte
            </dd>
          </>
        )}
      </dl>
    </section>
  )
}

function duration(secs: number) {
  const d = Math.floor(secs / 86400)
  const h = Math.floor((secs % 86400) / 3600)
  const m = Math.floor((secs % 3600) / 60)
  return d ? `${d} d ${h} h` : h ? `${h} h ${m} min` : `${m} min`
}

function Clients() {
  const [clients, setClients] = useState<Client[] | null>(null)
  const load = () => {
    api.clients().then(setClients)
  }
  useEffect(load, [])
  const revoke = async (c: Client) => {
    if (!confirm(`Zugriff für „${c.name}“ widerrufen? Alle Tokens dieses Clients werden ungültig.`)) return
    await api.revokeClient(c.id)
    load()
  }
  return (
    <section className="card">
      <h3>Verbundene Clients</h3>
      <p className="muted">
        Neue Agenten verbinden sich per OAuth über <code>/mcp</code>; API-Tokens legst du auf dem Server mit{' '}
        <code>blossomd token create</code> an.
      </p>
      {clients && clients.length === 0 && <p className="muted">Keine.</p>}
      {clients && clients.length > 0 && (
        <table>
          <thead>
            <tr>
              <th>Name</th>
              <th>Art</th>
              <th>Rechte</th>
              <th>Zuletzt aktiv</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {clients.map((c) => (
              <tr key={c.id}>
                <td>{c.name}</td>
                <td>{c.kind}</td>
                <td className="scopes">{c.scopes.join(' ')}</td>
                <td>{c.last_seen ? formatTime(c.last_seen) : 'nie'}</td>
                <td>
                  <button className="button small danger" onClick={() => revoke(c)}>
                    Widerrufen
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  )
}

function Suggestions() {
  const [items, setItems] = useState<MergeSuggestion[] | null>(null)
  const load = () => {
    api.suggestions().then(setItems).catch(() => setItems([]))
  }
  useEffect(load, [])
  const merge = async (from: MergeSuggestion['a'], into: MergeSuggestion['a']) => {
    if (!confirm(`„${from.name}“ in „${into.name}“ zusammenführen? „${from.name}“ wird Alias.`)) return
    await api.mergeEntity(from.id, into.id)
    load()
  }
  if (!items || items.length === 0) return null
  return (
    <section className="card">
      <h3>Mögliche doppelte Entitäten</h3>
      <ul className="plain suggestions">
        {items.map((s) => (
          <li key={`${s.a.id}-${s.b.id}`}>
            <a {...linkProps({ page: 'entity', id: s.a.id })}>{s.a.name}</a>
            {' ≈ '}
            <a {...linkProps({ page: 'entity', id: s.b.id })}>{s.b.name}</a>
            <small className="muted">
              {' '}
              {Math.round(s.score * 100)} % ({s.reason === 'name' ? 'Schreibweise' : 'Bedeutung'})
            </small>
            <span className="actions">
              <button className="button small" onClick={() => merge(s.b, s.a)}>
                → {s.a.name}
              </button>
              <button className="button small" onClick={() => merge(s.a, s.b)}>
                → {s.b.name}
              </button>
            </span>
          </li>
        ))}
      </ul>
    </section>
  )
}

function Audit() {
  const [entries, setEntries] = useState<AuditEntry[]>([])
  const [done, setDone] = useState(false)
  const [clients, setClients] = useState<Client[]>([])
  const names = useMemo(() => new Map(clients.map((c) => [c.id, c.name])), [clients])
  const more = async (before: number) => {
    const page = await api.audit(before, 50)
    setEntries((cur) => [...cur, ...page])
    setDone(page.length < 50)
  }
  useEffect(() => {
    api.audit(undefined, 50).then((page) => {
      setEntries(page)
      setDone(page.length < 50)
    })
    api.clients().then(setClients).catch(() => undefined)
  }, [])
  return (
    <section className="card">
      <h3>Audit-Log</h3>
      <table>
        <thead>
          <tr>
            <th>Zeit</th>
            <th>Client</th>
            <th>Aktion</th>
            <th>Ziel</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((e) => (
            <tr key={e.seq}>
              <td>{formatTime(e.ts)}</td>
              <td>{e.client_id ? (names.get(e.client_id) ?? '?') : 'Web'}</td>
              <td>{e.action}</td>
              <td className="target">{e.target}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {!done && entries.length > 0 && (
        <button className="button" onClick={() => more(entries[entries.length - 1].seq)}>
          Ältere laden
        </button>
      )}
    </section>
  )
}
