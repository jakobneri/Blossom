// Code-Übersicht (`/code`): Liste aller hochgeladenen Code-Graphen samt globaler Symbolsuche.
import { useEffect, useState } from 'react'
import {
  ApiError,
  api,
  formatRelativeTime,
  formatTime,
  type CodeGraphSummary,
  type CodeSymbolHit,
} from '../api.ts'
import CodeSymbolSearch from '../components/CodeSymbolSearch.tsx'
import { TrashIcon } from '../components/Icons.tsx'
import { useI18n } from '../i18n.tsx'
import { linkProps, navigate } from '../router.ts'

function safeExternalUrl(url: string | null | undefined): string | null {
  if (!url) return null
  try {
    const parsed = new URL(url)
    return parsed.protocol === 'http:' || parsed.protocol === 'https:' ? parsed.toString() : null
  } catch {
    return null
  }
}

export default function CodesView() {
  const { locale, t } = useI18n()
  const [graphs, setGraphs] = useState<CodeGraphSummary[] | null>(null)
  const [error, setError] = useState('')
  const [conflictError, setConflictError] = useState('')
  const [confirmGraph, setConfirmGraph] = useState<CodeGraphSummary | null>(null)
  const [deleting, setDeleting] = useState(false)

  useEffect(() => {
    let cancelled = false
    api
      .codeGraphs()
      .then((list) => {
        if (!cancelled) setGraphs(list)
      })
      .catch((e: Error) => {
        if (!cancelled) setError(e.message)
      })
    return () => {
      cancelled = true
    }
  }, [])

  useEffect(() => {
    if (!confirmGraph) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !deleting) setConfirmGraph(null)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [confirmGraph, deleting])

  const openSymbol = (hit: CodeSymbolHit) => {
    navigate({ page: 'code', id: hit.graph_id, symbol: hit.key }, { from: 'codes' })
  }

  const confirmDelete = async () => {
    if (!confirmGraph || deleting) return
    const target = confirmGraph
    setDeleting(true)
    setError('')
    setConflictError('')
    try {
      await api.deleteCodeGraph(target.id, target.version)
      setGraphs((prev) => (prev ? prev.filter((g) => g.id !== target.id) : prev))
      setConfirmGraph(null)
    } catch (e) {
      setConfirmGraph(null)
      if (e instanceof ApiError && e.status === 409) {
        setConflictError(t('codes.conflict', { name: target.name }))
        try {
          const fresh = await api.codeGraphs()
          setGraphs(fresh)
        } catch (reloadErr) {
          setError(reloadErr instanceof Error ? reloadErr.message : String(reloadErr))
        }
      } else {
        setError(e instanceof Error ? e.message : String(e))
      }
    } finally {
      setDeleting(false)
    }
  }

  return (
    <section className="page">
      <header className="page-head">
        <div>
          <h2>{t('codes.title')}</h2>
          <p className="muted">{t('codes.subtitle')}</p>
        </div>
        <div className="codes-search-wrap">
          <CodeSymbolSearch
            queryServer
            showGraphName
            placeholder={t('codes.searchPlaceholder')}
            onSelect={openSymbol}
          />
        </div>
      </header>

      {conflictError && (
        <p className="code-graph-banner code-graph-conflict" role="alert">
          {conflictError}
        </p>
      )}
      {error && (
        <p className="code-graph-banner code-graph-error" role="alert">
          {error}
        </p>
      )}
      {!graphs && !error && <p className="muted">{t('common.loading')}</p>}
      {graphs && graphs.length === 0 && (
        <div className="empty">
          <p className="muted">
            {t('codes.emptyBefore')} <code>deploy/code/push-graph.sh</code> {t('codes.emptyAfter')}
          </p>
        </div>
      )}
      {graphs && graphs.length > 0 && (
        <ul className="code-graphs-list">
          {graphs.map((g) => {
            const safeUrl = safeExternalUrl(g.repo_url)
            const shortCommit = g.built_at_commit ? g.built_at_commit.slice(0, 7) : ''
            return (
              <li
                key={g.id}
                className="code-graph-item"
                onClick={(e) => {
                  if ((e.target as HTMLElement).closest('a, button')) return
                  navigate({ page: 'code', id: g.id }, { from: 'codes' })
                }}
              >
                <div className="code-graph-head">
                  <div className="code-graph-head-main">
                    <a className="code-graph-title" {...linkProps({ page: 'code', id: g.id }, { from: 'codes' })}>
                      <strong>{g.name}</strong>
                    </a>
                    {shortCommit && <code className="code-commit">{shortCommit}</code>}
                  </div>
                  <button
                    type="button"
                    className="code-graph-delete"
                    aria-label={t('codes.deleteLabel')}
                    data-tip={t('codes.deleteLabel')}
                    data-tip-pos="top-end"
                    onClick={(e) => {
                      e.stopPropagation()
                      setConfirmGraph(g)
                    }}
                  >
                    <TrashIcon size={15} />
                  </button>
                </div>
                <div className="code-graph-meta muted">
                  <span>
                    {g.node_count === 1 ? t('codes.oneSymbol') : t('codes.manySymbols', { count: g.node_count })} ·{' '}
                    {g.edge_count === 1 ? t('codes.oneEdge') : t('codes.manyEdges', { count: g.edge_count })}
                  </span>
                  <span title={formatTime(g.updated_at, locale)}>
                    {t('codes.updatedRel', { rel: formatRelativeTime(g.updated_at, undefined, locale) })}
                  </span>
                </div>
                {safeUrl && (
                  <a className="code-graph-repo" href={safeUrl} target="_blank" rel="noreferrer noopener">
                    {g.repo_url}
                  </a>
                )}
              </li>
            )
          })}
        </ul>
      )}

      {confirmGraph && (
        <div
          className="code-graph-dialog-backdrop"
          role="presentation"
          onClick={() => {
            if (!deleting) setConfirmGraph(null)
          }}
        >
          <div
            className="code-graph-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="code-graph-delete-title"
            onClick={(e) => e.stopPropagation()}
          >
            <h3 id="code-graph-delete-title">{t('codes.deleteTitle')}</h3>
            <p>
              {t('codes.deleteConfirm')}{' '}
              <strong className="code-graph-dialog-name">{confirmGraph.name}</strong>
              {t('codes.deleteConfirmSuffix')}
            </p>
            <p className="muted">
              {t('codes.deleteHintBefore')} <code>deploy/code/push-graph.sh</code> {t('codes.deleteHintAfter')}
            </p>
            <div className="actions code-graph-dialog-actions">
              <button
                type="button"
                className="button ghost"
                disabled={deleting}
                onClick={() => setConfirmGraph(null)}
              >
                {t('common.cancel')}
              </button>
              <button
                type="button"
                className="button danger code-graph-confirm-delete"
                disabled={deleting}
                onClick={confirmDelete}
              >
                {deleting ? t('common.deleting') : t('common.delete')}
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  )
}
