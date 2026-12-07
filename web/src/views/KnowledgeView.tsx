import { useEffect, useMemo, useState } from 'react'
import { ApiError, api, formatTime, type Client, type Knowledge, type KnowledgeKind } from '../api.ts'

const KINDS: { value: KnowledgeKind; label: string }[] = [
  { value: 'fact', label: 'Fakt' },
  { value: 'preference', label: 'Vorliebe' },
  { value: 'reference', label: 'Referenz' },
  { value: 'summary', label: 'Zusammenfassung' },
]
const kindLabel = (k: KnowledgeKind) => KINDS.find((x) => x.value === k)?.label ?? k
const PAGE = 200

export default function KnowledgeView({ focus }: { focus?: string }) {
  const [loaded, setLoaded] = useState<{ key: string; items: Knowledge[] } | null>(null)
  const [clients, setClients] = useState<Client[]>([])
  const [kind, setKind] = useState('')
  const [agent, setAgent] = useState('')
  const [text, setText] = useState('')
  const [showDeleted, setShowDeleted] = useState(false)
  const [more, setMore] = useState(false)

  useEffect(() => {
    api.clients().then(setClients).catch(() => setClients([]))
  }, [])
  const key = `${kind}|${showDeleted}|${focus ?? ''}`
  const items = loaded?.key === key ? loaded.items : null
  const setItems = (f: (cur: Knowledge[] | null) => Knowledge[] | null) =>
    setLoaded((l) => (l ? { key: l.key, items: f(l.items) ?? [] } : l))
  useEffect(() => {
    api.knowledge({ kind: kind || undefined, include_deleted: showDeleted, limit: PAGE }).then(async (k) => {
      // Aus Suche oder Graph verlinkter Eintrag, der nicht auf der ersten Seite steht.
      if (focus && !k.some((x) => x.id === focus)) {
        const one = await api.knowledgeItem(focus).catch(() => null)
        if (one) k = [one, ...k]
      }
      setLoaded({ key, items: k })
      setMore(k.length >= PAGE)
    })
  }, [key, kind, showDeleted, focus])

  const loadMore = async () => {
    const next = await api.knowledge({ kind: kind || undefined, include_deleted: showDeleted, limit: PAGE, offset: items?.length ?? 0 })
    setItems((cur) => [...(cur ?? []), ...next])
    setMore(next.length === PAGE)
  }

  const clientName = useMemo(() => new Map(clients.map((c) => [c.id, c.name])), [clients])
  const agents = useMemo(() => {
    const ids = new Set((items ?? []).map((k) => k.created_by ?? ''))
    return [...ids].map((id) => ({ id, name: id ? (clientName.get(id) ?? 'Unbekannter Client') : 'Web / ohne Client' }))
  }, [items, clientName])

  const visible = (items ?? []).filter(
    (k) =>
      (!agent || (k.created_by ?? '') === (agent === '-' ? '' : agent)) &&
      (!text || k.content.toLowerCase().includes(text.toLowerCase())),
  )

  const replace = (k: Knowledge) => setItems((cur) => cur?.map((x) => (x.id === k.id ? k : x)) ?? null)

  return (
    <section className="page">
      <header className="page-head">
        <h2>Agent-Wissen</h2>
        <div className="filters">
          <input type="search" placeholder="Filtern …" value={text} onChange={(e) => setText(e.target.value)} aria-label="Text filtern" />
          <select value={kind} onChange={(e) => setKind(e.target.value)} aria-label="Art">
            <option value="">Alle Arten</option>
            {KINDS.map((k) => (
              <option key={k.value} value={k.value}>
                {k.label}
              </option>
            ))}
          </select>
          <select value={agent} onChange={(e) => setAgent(e.target.value)} aria-label="Agent">
            <option value="">Alle Agenten</option>
            {agents.map((a) => (
              <option key={a.id || '-'} value={a.id || '-'}>
                {a.name}
              </option>
            ))}
          </select>
          <label className="check">
            <input type="checkbox" checked={showDeleted} onChange={(e) => setShowDeleted(e.target.checked)} /> Gelöschte
          </label>
        </div>
      </header>
      {!items && <p className="muted">Lädt …</p>}
      {items && visible.length === 0 && <p className="muted">Keine Einträge.</p>}
      <ul className="knowledge">
        {visible.map((k) => (
          <Item key={k.id} k={k} focused={k.id === focus} agent={k.created_by ? clientName.get(k.created_by) : undefined} onSaved={replace} />
        ))}
      </ul>
      {more && (
        <button className="button" onClick={loadMore}>
          Mehr laden
        </button>
      )}
    </section>
  )
}

function Item({ k, focused, agent, onSaved }: { k: Knowledge; focused: boolean; agent?: string; onSaved: (k: Knowledge) => void }) {
  const [editing, setEditing] = useState(false)
  const [content, setContent] = useState(k.content)
  const [kind, setKind] = useState(k.kind)
  const [error, setError] = useState('')

  useEffect(() => {
    if (focused) document.getElementById(`k-${k.id}`)?.scrollIntoView({ block: 'center' })
  }, [focused, k.id])

  const save = async () => {
    try {
      onSaved(await api.updateKnowledge(k.id, { content, kind, version: k.version }))
      setEditing(false)
      setError('')
    } catch (e) {
      setError(e instanceof ApiError && e.status === 409 ? 'Inzwischen geändert, bitte neu laden.' : (e as Error).message)
    }
  }
  const remove = async () => {
    if (!confirm('Eintrag löschen? Er bleibt in den Versionen erhalten.')) return
    try {
      onSaved(await api.deleteKnowledge(k.id, k.version))
    } catch (e) {
      setError((e as Error).message)
    }
  }

  return (
    <li id={`k-${k.id}`} className={`${focused ? 'focused' : ''}${k.deleted_at ? ' deleted' : ''}`}>
      <div className="k-meta">
        <span className={`kind kind-${k.kind}`}>{kindLabel(k.kind)}</span>
        {k.scope && <span className="tag">{k.scope}</span>}
        <small className="muted">
          {agent ?? (k.created_by ? 'Unbekannter Client' : 'Web')} · {formatTime(k.updated_at)}
          {k.deleted_at ? ' · gelöscht' : ''}
        </small>
      </div>
      {editing ? (
        <div className="k-edit">
          <textarea value={content} onChange={(e) => setContent(e.target.value)} rows={4} />
          <div className="actions">
            <select value={kind} onChange={(e) => setKind(e.target.value as KnowledgeKind)}>
              {KINDS.map((x) => (
                <option key={x.value} value={x.value}>
                  {x.label}
                </option>
              ))}
            </select>
            <button className="button primary" onClick={save}>
              Speichern
            </button>
            <button className="button ghost" onClick={() => setEditing(false)}>
              Abbrechen
            </button>
          </div>
        </div>
      ) : (
        <p className="k-content">{k.content}</p>
      )}
      {k.source_ref && <small className="muted">Quelle: {k.source_ref}</small>}
      {error && <p className="error">{error}</p>}
      {!editing && !k.deleted_at && (
        <div className="actions">
          <button className="button small ghost" onClick={() => setEditing(true)}>
            Bearbeiten
          </button>
          <button className="button small ghost danger" onClick={remove}>
            Löschen
          </button>
        </div>
      )}
    </li>
  )
}
