// Symbolsuche für Code-Graphen (ADR 0011): lokal über geladene Knoten + Server-Fallback.
import { useEffect, useMemo, useRef, useState } from 'react'
import {
  api,
  formatSymbolLocation,
  getSymbolLabel,
  type CodeGraphNode,
  type CodeSymbolHit,
  type CodeSymbolKind,
  type Id,
} from '../api.ts'
import { useDebounced } from '../hooks.ts'
import { useI18n } from '../i18n.tsx'

const MAX_SUGGESTIONS = 8
const DEBOUNCE_MS = 150

function matchRank(label: string, sourceFile: string | null | undefined, lowerQuery: string): number {
  const lowerLabel = label.toLowerCase()
  if (lowerLabel === lowerQuery) return 0
  if (lowerLabel.startsWith(lowerQuery)) return 1
  if (lowerLabel.includes(lowerQuery)) return 2
  if (sourceFile?.toLowerCase().includes(lowerQuery)) return 3
  return -1
}

function compareHits(a: CodeSymbolHit, b: CodeSymbolHit, lowerQuery: string): number {
  const ra = matchRank(a.label, a.source_file, lowerQuery)
  const rb = matchRank(b.label, b.source_file, lowerQuery)
  if (ra !== rb) return ra - rb
  if (b.degree !== a.degree) return b.degree - a.degree
  if (a.label !== b.label) return a.label < b.label ? -1 : 1
  return a.key < b.key ? -1 : a.key > b.key ? 1 : 0
}

function searchLocal(nodes: CodeGraphNode[], graphId: Id, lowerQuery: string): CodeSymbolHit[] {
  const hits: CodeSymbolHit[] = []
  for (const n of nodes) {
    if (matchRank(n.label, n.source_file, lowerQuery) < 0) continue
    hits.push({
      graph_id: graphId,
      graph_name: '',
      key: n.id,
      label: n.label,
      kind: n.kind,
      source_file: n.source_file,
      source_location: n.source_location,
      degree: n.degree,
    })
  }
  hits.sort((a, b) => compareHits(a, b, lowerQuery))
  return hits.slice(0, MAX_SUGGESTIONS)
}

function ShapeIcon({ kind }: { kind: CodeSymbolKind }) {
  return (
    <svg
      className={`symbol-shape kind-${kind}`}
      width="13"
      height="13"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.6"
      aria-hidden="true"
    >
      {kind === 'file' ? (
        <rect x="3" y="3" width="10" height="10" rx="1.5" />
      ) : kind === 'class' || kind === 'struct' ? (
        <polygon points="8,2 14,8 8,14 2,8" />
      ) : kind === 'function' || kind === 'method' ? (
        <circle cx="8" cy="8" r="5" />
      ) : (
        <polygon points="8,2.5 14,13 2,13" />
      )}
    </svg>
  )
}

export default function CodeSymbolSearch({
  graphId,
  localNodes,
  queryServer = false,
  showGraphName = false,
  placeholder,
  className = '',
  onSelect,
}: {
  graphId?: Id
  localNodes?: CodeGraphNode[]
  queryServer?: boolean
  showGraphName?: boolean
  placeholder?: string
  className?: string
  onSelect: (hit: CodeSymbolHit) => void
}) {
  const { locale, t } = useI18n()
  const resolvedPlaceholder = placeholder ?? t('codeSearch.defaultPlaceholder')
  const [q, setQ] = useState('')
  const [open, setOpen] = useState(false)
  const [activeIndex, setActiveIndex] = useState(0)
  const [serverRes, setServerRes] = useState<{ key: string; hits: CodeSymbolHit[] } | null>(null)
  const containerRef = useRef<HTMLDivElement>(null)

  const trimmed = q.trim()
  const term = useDebounced(trimmed, DEBOUNCE_MS)
  const validTerm = term.length >= 2 && term.length <= 100
  const reqKey = `${graphId ?? ''}|${term}`

  useEffect(() => {
    if (!queryServer || !validTerm) return
    let stale = false
    api
      .searchCodeSymbols(term, { graph: graphId, limit: MAX_SUGGESTIONS })
      .then((hits) => {
        if (!stale) setServerRes({ key: reqKey, hits })
      })
      .catch(() => {
        if (!stale) setServerRes({ key: reqKey, hits: [] })
      })
    return () => {
      stale = true
    }
  }, [queryServer, validTerm, term, graphId, reqKey])

  useEffect(() => {
    const onPointerDown = (e: PointerEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false)
      }
    }
    document.addEventListener('pointerdown', onPointerDown)
    return () => document.removeEventListener('pointerdown', onPointerDown)
  }, [])

  const lowerTerm = term.toLowerCase()
  const localHits = useMemo(() => {
    if (!localNodes || !validTerm) return []
    return searchLocal(localNodes, graphId ?? '', lowerTerm)
  }, [localNodes, graphId, validTerm, lowerTerm])

  const serverReady = !queryServer || serverRes?.key === reqKey
  const hits = useMemo(() => {
    if (!validTerm || trimmed.length < 2) return []
    const serverHits = queryServer && serverRes?.key === reqKey ? serverRes.hits : []
    if (!localNodes) return serverHits.slice(0, MAX_SUGGESTIONS)
    if (serverHits.length === 0) return localHits

    const seen = new Map<string, CodeSymbolHit>()
    for (const h of localHits) seen.set(`${h.graph_id}:${h.key}`, h)
    for (const h of serverHits) {
      const k = `${h.graph_id}:${h.key}`
      // Server-Treffer kennt den Gesamtgrad auch bei gekürztem Graph.
      seen.set(k, h)
    }
    return [...seen.values()].sort((a, b) => compareHits(a, b, lowerTerm)).slice(0, MAX_SUGGESTIONS)
  }, [validTerm, trimmed.length, queryServer, serverRes, reqKey, localNodes, localHits, lowerTerm])

  const showDropdown = open && trimmed.length >= 2 && validTerm && (hits.length > 0 || serverReady)
  const boundedIndex = hits.length > 0 ? Math.min(activeIndex, hits.length - 1) : -1

  const choose = (hit: CodeSymbolHit) => {
    setQ('')
    setOpen(false)
    setActiveIndex(0)
    onSelect(hit)
  }

  return (
    <div ref={containerRef} className={`code-symbol-search${className ? ` ${className}` : ''}`}>
      <input
        type="search"
        value={q}
        placeholder={resolvedPlaceholder}
        aria-label={resolvedPlaceholder}
        aria-expanded={showDropdown}
        aria-autocomplete="list"
        onFocus={() => setOpen(true)}
        onChange={(e) => {
          setQ(e.target.value)
          setOpen(true)
          setActiveIndex(0)
        }}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown') {
            if (!hits.length) return
            e.preventDefault()
            setOpen(true)
            setActiveIndex((i) => (i + 1) % hits.length)
          } else if (e.key === 'ArrowUp') {
            if (!hits.length) return
            e.preventDefault()
            setOpen(true)
            setActiveIndex((i) => (i - 1 + hits.length) % hits.length)
          } else if (e.key === 'Enter') {
            if (showDropdown && boundedIndex >= 0 && hits[boundedIndex]) {
              e.preventDefault()
              choose(hits[boundedIndex])
            }
          } else if (e.key === 'Escape') {
            if (showDropdown) {
              e.preventDefault()
              setOpen(false)
            } else if (q) {
              setQ('')
            }
          }
        }}
      />
      {showDropdown && (
        <ul className="hits code-symbol-hits" role="listbox">
          {hits.length === 0 ? (
            <li className="muted">{t('codeSearch.noneFound')}</li>
          ) : (
            hits.map((hit, idx) => {
              const loc = formatSymbolLocation(hit)
              const active = idx === boundedIndex
              return (
                <li key={`${hit.graph_id}:${hit.key}`} role="option" aria-selected={active}>
                  <button
                    type="button"
                    className={active ? 'active' : undefined}
                    onMouseEnter={() => setActiveIndex(idx)}
                    onClick={() => choose(hit)}
                  >
                    <span className="code-hit-head">
                      <ShapeIcon kind={hit.kind} />
                      <span className={`kind kind-${hit.kind}`}>{getSymbolLabel(hit.kind, locale)}</span>
                      {showGraphName && hit.graph_name && <small className="muted">{hit.graph_name}</small>}
                    </span>
                    <strong className="code-hit-label">{hit.label}</strong>
                    {loc && <small className="muted code-hit-loc">{loc}</small>}
                  </button>
                </li>
              )
            })
          )}
        </ul>
      )}
    </div>
  )
}
