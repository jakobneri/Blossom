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
import { CloseIcon, EditIcon, HistoryIcon, TrashIcon } from '../components/Icons.tsx'
import { useI18n, type TranslationKey } from '../i18n.tsx'
import { linkProps } from '../router.ts'
import { restoreDeletedKnowledge } from '../trash.ts'

const KIND_KEYS: { value: KnowledgeKind; labelKey: TranslationKey }[] = [
  { value: 'fact', labelKey: 'knowledge.fact' },
  { value: 'preference', labelKey: 'knowledge.preference' },
  { value: 'reference', labelKey: 'knowledge.reference' },
  { value: 'summary', labelKey: 'knowledge.summary' },
]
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
  const { t } = useI18n()
  const kindLabel = useCallback((v: KnowledgeKind) => {
    const found = KIND_KEYS.find((x) => x.value === v)
    return found ? t(found.labelKey) : v
  }, [t])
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
    return [...ids].map((id) => ({ id, name: id ? (clientName.get(id) ?? t('knowledge.unknownClient')) : t('knowledge.webNoClient') }))
  }, [items, clientName, t])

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
        <h2>{t('knowledge.title')}</h2>
        <div className="filters">
          <input type="search" placeholder={t('common.filter')} value={text} onChange={(e) => setText(e.target.value)} aria-label={t('knowledge.filterAria')} />
          <select value={kind} onChange={(e) => setKind(e.target.value)} aria-label={t('knowledge.kindAria')}>
            <option value="">{t('knowledge.allKinds')}</option>
            {KIND_KEYS.map((k) => (
              <option key={k.value} value={k.value}>
                {t(k.labelKey)}
              </option>
            ))}
          </select>
          <select value={agent} onChange={(e) => setAgent(e.target.value)} aria-label={t('knowledge.agentAria')}>
            <option value="">{t('knowledge.allAgents')}</option>
            {agents.map((a) => (
              <option key={a.id || '-'} value={a.id || '-'}>
                {a.name}
              </option>
            ))}
          </select>
          <label className="check">
            <input type="checkbox" checked={showExpired} onChange={(e) => setShowExpired(e.target.checked)} /> {t('common.showExpired')}
          </label>
          <label className="check">
            <input type="checkbox" checked={showDeleted} onChange={(e) => setShowDeleted(e.target.checked)} /> {t('common.showDeleted')}
          </label>
        </div>
      </header>
      {!items && <p className="muted">{t('common.loading')}</p>}
      {items && visible.length === 0 && <p className="muted">{t('knowledge.noEntries')}</p>}
      <ul className="knowledge">
        {visible.map((k) => (
          <Item
            key={k.id}
            k={k}
            focused={k.id === focus}
            clientNames={clientName}
            kindLabel={kindLabel}
            onSaved={replace}
            onConflict={reloadList}
          />
        ))}
      </ul>
      {more && (
        <button className="button" onClick={loadMore}>
          {t('knowledge.loadMore')}
        </button>
      )}
    </section>
  )
}

function Item({
  k,
  focused,
  clientNames,
  kindLabel,
  onSaved,
  onConflict,
}: {
  k: Knowledge
  focused: boolean
  clientNames: ReadonlyMap<Id, string>
  kindLabel: (v: KnowledgeKind) => string
  onSaved: (k: Knowledge) => void
  onConflict: () => void
}) {
  const { locale, t } = useI18n()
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
      setError(t('knowledge.conflictInline'))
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
    if (!confirm(t('knowledge.deleteConfirmFull'))) return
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
          {agent ?? (k.created_by ? t('knowledge.unknownClient') : t('knowledge.web'))} · {formatTime(k.updated_at, locale)} · v{k.version}
          {k.valid_to != null &&
            (expired ? t('knowledge.expiredAtMeta', { time: formatTime(k.valid_to, locale) }) : t('knowledge.validUntilMeta', { time: formatTime(k.valid_to, locale) }))}
          {k.deleted_at ? ` · ${t('knowledge.deleted')}` : ''}
        </small>
      </div>
      {editing ? (
        <div className="k-edit">
          <textarea value={content} onChange={(e) => setContent(e.target.value)} rows={4} />
          <div className="actions">
            <select value={kind} onChange={(e) => setKind(e.target.value as KnowledgeKind)}>
              {KIND_KEYS.map((x) => (
                <option key={x.value} value={x.value}>
                  {t(x.labelKey)}
                </option>
              ))}
            </select>
            <label className="k-valid-to">
              <span>{t('knowledge.validTo')}</span>
              <input
                type="date"
                aria-label={t('knowledge.validTo')}
                value={validToDate}
                onChange={(e) => setValidToDate(e.target.value)}
              />
              {validToDate && (
                <button
                  type="button"
                  className="icon-btn small ghost"
                  onClick={() => setValidToDate('')}
                  aria-label={t('knowledge.clearExpiry')}
                  data-tip={t('knowledge.clearExpiry')}
                >
                  <CloseIcon size={13} />
                </button>
              )}
            </label>
            <button className="button primary" onClick={save}>
              {t('common.save')}
            </button>
            <button className="button ghost" onClick={() => setEditing(false)}>
              {t('common.cancel')}
            </button>
          </div>
        </div>
      ) : (
        <p className="k-content">{k.content}</p>
      )}
      {k.supersedes && (
        <small className="k-supersede">
          {t('entity.supersedes')}{' '}
          <a {...linkProps({ page: 'knowledge', focus: k.supersedes.id })}>{k.supersedes.preview}</a>
        </small>
      )}
      {k.superseded_by && (
        <small className="k-supersede">
          {t('entity.supersededBy')}{' '}
          <a {...linkProps({ page: 'knowledge', focus: k.superseded_by.id })}>{k.superseded_by.preview}</a>
        </small>
      )}
      {k.source_ref && <small className="muted">{t('knowledge.sourcePrefix', { source: k.source_ref })}</small>}
      {error && (
        <p className="banner warn" role="alert">
          {error}
        </p>
      )}
      {!editing && (
        <div className="actions">
          {!k.deleted_at ? (
            <>
              <button
                type="button"
                className="icon-btn small ghost"
                onClick={startEdit}
                aria-label={t('knowledge.edit')}
                data-tip={t('knowledge.edit')}
              >
                <EditIcon size={14} />
              </button>
              <button
                type="button"
                className="icon-btn small ghost danger"
                onClick={remove}
                aria-label={t('common.delete')}
                data-tip={t('common.delete')}
              >
                <TrashIcon size={14} />
              </button>
            </>
          ) : (
            <button className="button small" disabled={restoring} onClick={restoreDeleted}>
              {restoring ? t('common.restoring') : t('common.restore')}
            </button>
          )}
          <button
            type="button"
            className={`icon-btn small ghost${showVersions ? ' active' : ''}`}
            aria-expanded={showVersions}
            aria-label={t('knowledge.versions')}
            data-tip={t('knowledge.versions')}
            onClick={() => setShowVersions((v) => !v)}
          >
            <HistoryIcon size={14} />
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
                { label: t('knowledge.metaKind'), value: kindLabel(r.snapshot.kind) },
                { label: t('knowledge.metaScope'), value: r.snapshot.scope ?? '' },
                { label: t('knowledge.metaSource'), value: r.snapshot.source_ref ?? '' },
                { label: t('knowledge.metaStatus'), value: r.snapshot.deleted_at ? t('knowledge.deleted') : '' },
              ],
            })}
            renderPreview={(r) => (
              <>
                <div className="k-meta">
                  <span className={`kind kind-${r.snapshot.kind}`}>{kindLabel(r.snapshot.kind)}</span>
                  {r.snapshot.scope && <span className="tag">{r.snapshot.scope}</span>}
                  {r.snapshot.deleted_at && <span className="muted">{t('knowledge.deleted')}</span>}
                </div>
                <div>{r.snapshot.content}</div>
                {r.snapshot.source_ref && <small className="muted">{t('knowledge.sourcePrefix', { source: r.snapshot.source_ref })}</small>}
              </>
            )}
          />
        </div>
      )}
    </li>
  )
}
