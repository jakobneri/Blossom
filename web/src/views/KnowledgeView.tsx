import { useCallback, useEffect, useMemo, useState } from 'react'
import {
  ApiError,
  api,
  formatTime,
  isKnowledgeExpired,
  type Client,
  type Id,
  type Knowledge,
  type KnowledgeKind,
  type Ts,
} from '../api.ts'
import Versions from '../components/Versions.tsx'
import { linkProps } from '../router.ts'
import { restoreDeletedKnowledge } from '../trash.ts'

const KINDS: { value: KnowledgeKind; label: string }[] = [
  { value: 'fact', label: 'Fakt' },
  { value: 'preference', label: 'Vorliebe' },
  { value: 'reference', label: 'Referenz' },
  { value: 'summary', label: 'Zusammenfassung' },
]
const kindLabel = (k: KnowledgeKind) => KINDS.find((x) => x.value === k)?.label ?? k
const PAGE = 200

function toDateInput(ts: Ts | null | undefined): string {
  if (ts == null) return ''
  const d = new Date(ts)
  const y = d.getFullYear()
  const m = String(d.getMonth() + 1).padStart(2, '0')
  const day = String(d.getDate()).padStart(2, '0')
  return `${y}-${m}-${day}`
}

function fromDateInput(value: string): Ts | null {
  if (!value) return null
  // „Gültig bis“ gilt einschließlich des gewählten Tags: Ende des Tages, nicht Mitternacht davor.
  const ms = new Date(`${value}T23:59:59.999`).getTime()
  return Number.isNaN(ms) ? null : ms
}

export default function KnowledgeView({
  focus,
  onMaintenanceChanged,
}: {
  focus?: string
  onMaintenanceChanged?: () => void
}) {
  const [loaded, setLoaded] = useState<{ key: string; items: Knowledge[] } | null>(null)
  const [clients, setClients] = useState<Client[]>([])
  const [kind, setKind] = useState('')
  const [agent, setAgent] = useState('')
  const [text, setText] = useState('')
  const [showDeleted, setShowDeleted] = useState(false)
  const [showExpired, setShowExpired] = useState(false)
  const [more, setMore] = useState(false)
  const [reload, setReload] = useState(0)

  const reloadList = useCallback(() => setReload((r) => r + 1), [])

  useEffect(() => {
    api.clients().then(setClients).catch(() => setClients([]))
  }, [])
  const key = `${kind}|${showDeleted}|${focus ?? ''}`
  const items = loaded?.key === key ? loaded.items : null
  const setItems = (f: (cur: Knowledge[] | null) => Knowledge[] | null) =>
    setLoaded((l) => (l ? { key: l.key, items: f(l.items) ?? [] } : l))
  useEffect(() => {
    let stale = false
    api.knowledge({ kind: kind || undefined, include_deleted: showDeleted, limit: PAGE }).then(async (k) => {
      // Aus Suche oder Graph verlinkter Eintrag, der nicht auf der ersten Seite steht.
      if (focus && !k.some((x) => x.id === focus)) {
        const one = await api.knowledgeItem(focus).catch(() => null)
        if (one) k = [one, ...k]
      }
      if (stale) return
      setLoaded({ key, items: k })
      setMore(k.length >= PAGE)
    })
    return () => {
      stale = true
    }
  }, [key, kind, showDeleted, focus, reload])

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
      (showExpired || !isKnowledgeExpired(k) || k.id === focus) &&
      (!agent || (k.created_by ?? '') === (agent === '-' ? '' : agent)) &&
      (!text || k.content.toLowerCase().includes(text.toLowerCase())),
  )

  const replace = (k: Knowledge) => {
    setItems((cur) => cur?.map((x) => (x.id === k.id ? k : x)) ?? null)
    onMaintenanceChanged?.()
  }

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
            <input type="checkbox" checked={showExpired} onChange={(e) => setShowExpired(e.target.checked)} /> Abgelaufene zeigen
          </label>
          <label className="check">
            <input type="checkbox" checked={showDeleted} onChange={(e) => setShowDeleted(e.target.checked)} /> Gelöschte zeigen
          </label>
        </div>
      </header>
      {!items && <p className="muted">Lädt …</p>}
      {items && visible.length === 0 && <p className="muted">Keine Einträge.</p>}
      <ul className="knowledge">
        {visible.map((k) => (
          <Item
            key={k.id}
            k={k}
            focused={k.id === focus}
            clientNames={clientName}
            onSaved={replace}
            onConflict={reloadList}
          />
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

function Item({
  k,
  focused,
  clientNames,
  onSaved,
  onConflict,
}: {
  k: Knowledge
  focused: boolean
  clientNames: ReadonlyMap<Id, string>
  onSaved: (k: Knowledge) => void
  onConflict: () => void
}) {
  const [editing, setEditing] = useState(false)
  const [content, setContent] = useState(k.content)
  const [kind, setKind] = useState(k.kind)
  const [validToDate, setValidToDate] = useState(() => toDateInput(k.valid_to))
  const [error, setError] = useState('')
  const [showVersions, setShowVersions] = useState(false)
  const [restoring, setRestoring] = useState(false)
  const agent = k.created_by ? clientNames.get(k.created_by) : undefined
  const expired = isKnowledgeExpired(k)

  useEffect(() => {
    if (focused) document.getElementById(`k-${k.id}`)?.scrollIntoView({ block: 'center' })
  }, [focused, k.id])

  const startEdit = () => {
    setContent(k.content)
    setKind(k.kind)
    setValidToDate(toDateInput(k.valid_to))
    setError('')
    setEditing(true)
  }

  const handleError = (e: unknown, onConflictExtra?: () => void) => {
    if (e instanceof ApiError && e.status === 409) {
      onConflictExtra?.()
      setError('Konflikt: Dieser Eintrag wurde inzwischen geändert und neu geladen.')
      onConflict()
    } else {
      setError((e as Error).message)
    }
  }

  const save = async () => {
    try {
      const initialValidTo = toDateInput(k.valid_to)
      const patch: Parameters<typeof api.updateKnowledge>[1] = { content, kind, version: k.version }
      if (validToDate !== initialValidTo) {
        patch.valid_to = validToDate ? fromDateInput(validToDate) : null
      }
      onSaved(await api.updateKnowledge(k.id, patch))
      setEditing(false)
      setError('')
    } catch (e) {
      handleError(e, () => setEditing(false))
    }
  }
  const remove = async () => {
    if (!confirm('Eintrag löschen? Er bleibt in den Versionen erhalten.')) return
    setError('')
    try {
      onSaved(await api.deleteKnowledge(k.id, k.version))
    } catch (e) {
      handleError(e)
    }
  }
  const restoreDeleted = async () => {
    if (restoring) return
    setRestoring(true)
    setError('')
    try {
      const restored = await restoreDeletedKnowledge(k.id, k.version)
      onSaved(restored)
    } catch (e) {
      handleError(e)
    } finally {
      setRestoring(false)
    }
  }

  return (
    <li
      id={`k-${k.id}`}
      className={`${focused ? 'focused' : ''}${k.deleted_at ? ' deleted' : ''}${expired ? ' expired' : ''}`}
    >
      <div className="k-meta">
        <span className={`kind kind-${k.kind}`}>{kindLabel(k.kind)}</span>
        {k.scope && <span className="tag">{k.scope}</span>}
        <small className="muted">
          {agent ?? (k.created_by ? 'Unbekannter Client' : 'Web')} · {formatTime(k.updated_at)} · v{k.version}
          {k.valid_to != null &&
            (expired ? ` · abgelaufen (${formatTime(k.valid_to)})` : ` · gültig bis ${formatTime(k.valid_to)}`)}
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
            <label className="k-valid-to">
              <span>Gültig bis</span>
              <input
                type="date"
                aria-label="Gültig bis"
                value={validToDate}
                onChange={(e) => setValidToDate(e.target.value)}
              />
              {validToDate && (
                <button type="button" className="button small ghost" onClick={() => setValidToDate('')}>
                  Ablauf entfernen
                </button>
              )}
            </label>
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
      {k.supersedes && (
        <small className="k-supersede">
          ersetzt{' '}
          <a {...linkProps({ page: 'knowledge', focus: k.supersedes.id })}>{k.supersedes.preview}</a>
        </small>
      )}
      {k.superseded_by && (
        <small className="k-supersede">
          ersetzt durch{' '}
          <a {...linkProps({ page: 'knowledge', focus: k.superseded_by.id })}>{k.superseded_by.preview}</a>
        </small>
      )}
      {k.source_ref && <small className="muted">Quelle: {k.source_ref}</small>}
      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}
      {!editing && (
        <div className="actions">
          {!k.deleted_at ? (
            <>
              <button className="button small ghost" onClick={startEdit}>
                Bearbeiten
              </button>
              <button className="button small ghost danger" onClick={remove}>
                Löschen
              </button>
            </>
          ) : (
            <button className="button small" disabled={restoring} onClick={restoreDeleted}>
              {restoring ? 'Wird wiederhergestellt …' : 'Wiederherstellen'}
            </button>
          )}
          <button
            type="button"
            className="button small ghost"
            aria-expanded={showVersions}
            onClick={() => setShowVersions((v) => !v)}
          >
            Versionen
          </button>
        </div>
      )}
      {showVersions && (
        <div className="k-versions">
          <Versions
            id={k.id}
            currentVersion={k.version}
            loadRevisions={api.knowledgeRevisions}
            restoreRevision={api.restoreKnowledge}
            clientNames={clientNames}
            onRestored={(restored) => {
              setError('')
              onSaved(restored)
            }}
            onConflict={onConflict}
            getDiffSource={(r) => ({
              text: r.snapshot.content,
              meta: [
                { label: 'Art', value: kindLabel(r.snapshot.kind) },
                { label: 'Bereich', value: r.snapshot.scope ?? '' },
                { label: 'Quelle', value: r.snapshot.source_ref ?? '' },
                { label: 'Status', value: r.snapshot.deleted_at ? 'gelöscht' : '' },
              ],
            })}
            renderPreview={(r) => (
              <>
                <div className="k-meta">
                  <span className={`kind kind-${r.snapshot.kind}`}>{kindLabel(r.snapshot.kind)}</span>
                  {r.snapshot.scope && <span className="tag">{r.snapshot.scope}</span>}
                  {r.snapshot.deleted_at && <span className="muted">gelöscht</span>}
                </div>
                <div>{r.snapshot.content}</div>
                {r.snapshot.source_ref && <small className="muted">Quelle: {r.snapshot.source_ref}</small>}
              </>
            )}
          />
        </div>
      )}
    </li>
  )
}
