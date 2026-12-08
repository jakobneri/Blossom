// 3D-Code-Graph (Spec §14, ADR 0010, ADR 0011): Symbole und Abhängigkeiten eines Repos über die gemeinsame Scene.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  api,
  formatSymbolLocation,
  SYMBOL_LABELS,
  type CodeConfidence,
  type CodeGraphEdge,
  type CodeGraphNode,
  type CodeGraphView as CodeGraphData,
  type CodeSymbolHit,
} from '../api.ts'
import CodeSymbolSearch from '../components/CodeSymbolSearch.tsx'
import { GraphCenterButton, GraphControls, Scene, type Highlight, type SceneNode } from '../graph/Scene.tsx'
import { edgeKey, nodeStyleForHighlight, type NodeStyle } from '../graph/nebula.ts'
import { navigate, type NavState } from '../router.ts'
import { useSettings } from '../settings.tsx'

type CodeSceneNode = CodeGraphNode & SceneNode

function computeCodeHighlight(data: CodeGraphData, startId: string, depth: number): Highlight {
  const nodes = new Set<string>([startId])
  const edges = new Set<string>()
  if (depth <= 0) return { selectedId: startId, nodes, edges }
  for (const e of data.edges) {
    if (e.src === startId) {
      nodes.add(e.dst)
      edges.add(edgeKey(e.src, e.dst, e.relation))
    } else if (e.dst === startId) {
      nodes.add(e.src)
      edges.add(edgeKey(e.src, e.dst, e.relation))
    }
  }
  return { selectedId: startId, nodes, edges }
}

export default function CodeGraphView({ id, symbol }: { id: string; symbol?: string }) {
  const { values } = useSettings()
  const [reloadSeq, setReloadSeq] = useState(0)
  const [fetchFocus, setFetchFocus] = useState<string | undefined>(symbol)
  const [prevSymbol, setPrevSymbol] = useState<string | undefined>(symbol)
  const [flyRequest, setFlyRequest] = useState<{ key: string; seq: number } | null>(() =>
    symbol ? { key: symbol, seq: 1 } : null,
  )
  const [result, setResult] = useState<{ id: string; seq: number; data?: CodeGraphData; error?: string } | null>(null)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [settling, setSettling] = useState(false)
  const centerRef = useRef(() => {})
  const focusRef = useRef((_nodeId: string) => {})
  const lastFlownSeqRef = useRef(0)

  const current = result?.id === id && result.seq === reloadSeq ? result : null
  const loading = current === null
  const data = current?.data ?? null
  const error = current?.error ?? ''

  const sceneNodes: CodeSceneNode[] = useMemo(
    () =>
      (data?.nodes ?? []).map((n) => ({
        ...n,
        detail: formatSymbolLocation(n) || undefined,
      })),
    [data],
  )

  const nodeById = useMemo(() => new Map(sceneNodes.map((n) => [n.id, n])), [sceneNodes])
  const selected = selectedId ? (nodeById.get(selectedId) ?? null) : null

  // Deep-Link-Wechsel auf demselben Code-Graph (z. B. über die Seitenleisten-Suche).
  if (symbol !== prevSymbol) {
    setPrevSymbol(symbol)
    if (symbol) {
      setFlyRequest((prev) => ({ key: symbol, seq: (prev?.seq ?? 1) + 1 }))
      if (data && nodeById.has(symbol)) {
        setSelectedId(symbol)
      } else {
        setFetchFocus(symbol)
        setReloadSeq((s) => s + 1)
      }
    }
  }

  useEffect(() => {
    let cancelled = false
    api
      .codeGraph(id, 5000, fetchFocus)
      .then((loaded) => {
        if (cancelled) return
        setResult({ id, seq: reloadSeq, data: loaded })
        if (fetchFocus && loaded.nodes.some((n) => n.id === fetchFocus)) {
          setSelectedId(fetchFocus)
        }
      })
      .catch((e: Error) => {
        if (!cancelled) setResult({ id, seq: reloadSeq, error: e.message })
      })
    return () => {
      cancelled = true
    }
  }, [id, reloadSeq, fetchFocus])

  // Nach Laden oder Deep-Link-Wechsel imperativ die Kamera zum Ziel-Knoten fliegen lassen.
  useEffect(() => {
    if (!data || !flyRequest || flyRequest.seq === lastFlownSeqRef.current) return
    if (!nodeById.has(flyRequest.key)) return
    lastFlownSeqRef.current = flyRequest.seq
    focusRef.current(flyRequest.key)
  }, [data, nodeById, flyRequest])

  const focusNode = useCallback(
    (key: string) => {
      if (nodeById.has(key)) {
        setSelectedId(key)
        focusRef.current(key)
      } else {
        setFlyRequest((prev) => ({ key, seq: (prev?.seq ?? 1) + 1 }))
        setFetchFocus(key)
        setReloadSeq((s) => s + 1)
      }
    },
    [nodeById],
  )

  const reload = useCallback(() => {
    setSelectedId(null)
    setFlyRequest(null)
    setFetchFocus(undefined)
    setReloadSeq((s) => s + 1)
  }, [])

  const centerView = useCallback(() => {
    setSelectedId(null)
    setFlyRequest(null)
    centerRef.current()
  }, [])

  const handleSelect = useCallback((n: CodeSceneNode | null) => {
    setSelectedId(n?.id ?? null)
  }, [])

  const handleSearchSelect = useCallback(
    (hit: CodeSymbolHit) => {
      focusNode(hit.key)
    },
    [focusNode],
  )

  const highlight = useMemo(
    () => (data && selected ? computeCodeHighlight(data, selected.id, values.graph.interaction.highlight_depth) : null),
    [data, selected, values.graph.interaction.highlight_depth],
  )

  const style = useCallback(
    (n: CodeSceneNode, puffEvery: number): NodeStyle =>
      nodeStyleForHighlight(n.id, highlight, puffEvery, values.graph.nodes),
    [highlight, values.graph.nodes],
  )

  const linkColor = useCallback(
    (e: CodeGraphEdge) => {
      const links = values.graph.links
      switch (e.confidence) {
        case 'EXTRACTED':
          return links.color_links_to
        case 'INFERRED':
          return links.color_mentions
        case 'AMBIGUOUS':
          return links.color_similar
        default:
          return links.color_other
      }
    },
    [values.graph.links],
  )

  const incidentEdges = useMemo(() => {
    if (!data || !selected) return []
    const items: { dir: '→' | '←'; relation: string; confidence: CodeConfidence; target: CodeSceneNode | undefined; label: string }[] = []
    for (const e of data.edges) {
      if (e.src === selected.id) {
        const target = nodeById.get(e.dst)
        items.push({ dir: '→', relation: e.relation, confidence: e.confidence, target, label: target?.label ?? e.dst })
      } else if (e.dst === selected.id) {
        const target = nodeById.get(e.src)
        items.push({ dir: '←', relation: e.relation, confidence: e.confidence, target, label: target?.label ?? e.src })
      }
    }
    return items
  }, [data, selected, nodeById])

  const clusterLabel =
    selected?.cluster != null ? data?.clusters.find((c) => c.id === selected.cluster)?.label : undefined
  const location = selected ? formatSymbolLocation(selected) : ''
  const shortCommit = data?.graph.built_at_commit ? data.graph.built_at_commit.slice(0, 7) : ''
  const fromCodes = (history.state as NavState)?.from === 'codes'
  const backRoute = fromCodes ? ({ page: 'codes' } as const) : ({ page: 'graph' } as const)
  const backLabel = fromCodes ? 'Code-Graphen' : 'Hauptgraph'
  const backTitle = fromCodes ? 'Zurück zu Code-Graphen' : 'Zurück zum Hauptgraph'

  return (
    <div className="graph-page">
      <div className="graph-topbar">
        <div className="graph-topbar-main">
          <button
            type="button"
            className="graph-back"
            onClick={() => navigate(backRoute)}
            aria-label={backTitle}
            title={backTitle}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <polyline points="15 18 9 12 15 6" />
            </svg>
            <span>{backLabel}</span>
          </button>
          {data && (
            <small
              className="graph-pill graph-title"
              title={data.graph.built_at_commit ? `${data.graph.name} @ ${data.graph.built_at_commit}` : data.graph.name}
            >
              <strong>{data.graph.name}</strong>
              {shortCommit && <span className="muted"> · {shortCommit}</span>}
            </small>
          )}
        </div>
        {data && sceneNodes.length > 0 && (
          <CodeSymbolSearch
            className="graph-symbol-search"
            graphId={id}
            localNodes={data.nodes}
            queryServer={data.truncated}
            onSelect={handleSearchSelect}
          />
        )}
      </div>
      <GraphControls settling={settling} truncated={data?.truncated} loading={loading} onReload={reload} />
      {error && <p className="error pad graph-msg">{error}</p>}
      {!data && !error && <p className="muted pad graph-msg">Lädt …</p>}
      {data && sceneNodes.length === 0 && <p className="muted pad graph-msg">Dieser Code-Graph enthält keine Symbole.</p>}
      {data && sceneNodes.length > 0 && (
        <Scene
          nodes={sceneNodes}
          edges={data.edges}
          clusters={data.clusters}
          style={style}
          highlight={highlight}
          linkColor={linkColor}
          onSelect={handleSelect}
          onSettling={setSettling}
          centerRef={centerRef}
          focusRef={focusRef}
        />
      )}
      {data && sceneNodes.length > 0 && <GraphCenterButton onCenter={centerView} />}
      {selected && (
        <div className="graph-card">
          <span className={`kind kind-${selected.kind}`}>{SYMBOL_LABELS[selected.kind] ?? 'Symbol'}</span>
          <strong>{selected.label}</strong>
          {location && <code className="graph-loc">{location}</code>}
          {clusterLabel && <small className="muted">Bereich: {clusterLabel}</small>}
          <small className="muted">
            {selected.degree === 1 ? '1 Verbindung' : `${selected.degree} Verbindungen`}
            {highlight && highlight.nodes.size > 1 ? ` · ${highlight.nodes.size - 1} direkt verbunden` : ''}
          </small>
          {incidentEdges.length > 0 && (
            <ul className="graph-edges">
              {incidentEdges.map((item, idx) => (
                <li key={idx}>
                  <button
                    type="button"
                    className="graph-edge-btn"
                    onClick={() => item.target && focusNode(item.target.id)}
                  >
                    <span className="graph-edge-rel muted">
                      {item.dir} {item.relation}
                    </span>
                    <span className="graph-edge-label">{item.label}</span>
                    <span className={`conf conf-${item.confidence.toLowerCase()}`}>{item.confidence}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          <div className="actions">
            <button className="button small ghost" onClick={() => setSelectedId(null)}>
              Schließen
            </button>
          </div>
        </div>
      )}
    </div>
  )
}
