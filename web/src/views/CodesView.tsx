// Code-Übersicht (`/code`): Liste aller hochgeladenen Code-Graphen samt globaler Symbolsuche.
import { useEffect, useState } from 'react'
import {
  api,
  formatRelativeTime,
  formatTime,
  type CodeGraphSummary,
  type CodeSymbolHit,
} from '../api.ts'
import CodeSymbolSearch from '../components/CodeSymbolSearch.tsx'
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
  const [graphs, setGraphs] = useState<CodeGraphSummary[] | null>(null)
  const [error, setError] = useState('')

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

  const openSymbol = (hit: CodeSymbolHit) => {
    navigate({ page: 'code', id: hit.graph_id, symbol: hit.key }, { from: 'codes' })
  }

  return (
    <section className="page">
      <header className="page-head">
        <div>
          <h2>Code-Graphen</h2>
          <p className="muted">Hochgeladene Repositories und durchsuchbare Symbole.</p>
        </div>
        <div className="codes-search-wrap">
          <CodeSymbolSearch
            queryServer
            showGraphName
            placeholder="Symbol in allen Graphen suchen …"
            onSelect={openSymbol}
          />
        </div>
      </header>

      {error && <p className="error">{error}</p>}
      {!graphs && !error && <p className="muted">Lädt …</p>}
      {graphs && graphs.length === 0 && (
        <div className="empty">
          <p className="muted">
            Noch keine Code-Graphen hochgeladen. Mit <code>deploy/code/push-graph.sh</code> kannst du ein
            Repository importieren.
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
                  if ((e.target as HTMLElement).closest('a')) return
                  navigate({ page: 'code', id: g.id }, { from: 'codes' })
                }}
              >
                <div className="code-graph-head">
                  <a className="code-graph-title" {...linkProps({ page: 'code', id: g.id }, { from: 'codes' })}>
                    <strong>{g.name}</strong>
                  </a>
                  {shortCommit && <code className="code-commit">{shortCommit}</code>}
                </div>
                <div className="code-graph-meta muted">
                  <span>
                    {g.node_count === 1 ? '1 Symbol' : `${g.node_count} Symbole`} ·{' '}
                    {g.edge_count === 1 ? '1 Kante' : `${g.edge_count} Kanten`}
                  </span>
                  <span title={formatTime(g.updated_at)}>aktualisiert {formatRelativeTime(g.updated_at)}</span>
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
    </section>
  )
}
