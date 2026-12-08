// 3D-Code-Graph (Spec §14, ADR 0010): Symbole und Abhängigkeiten eines Repos über die gemeinsame Scene.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  api,
  type CodeConfidence,
  type CodeGraphEdge,
  type CodeGraphNode,
  type CodeGraphView as CodeGraphData,
  type CodeSymbolKind,
} from '../api.ts'
import { GraphCenterButton, GraphControls, Scene, type Highlight, type SceneNode } from '../graph/Scene.tsx'
import { edgeKey, nodeStyleForHighlight, type NodeStyle } from '../graph/nebula.ts'
import { navigate } from '../router.ts'

const SYMBOL_LABELS: Record<CodeSymbolKind, string> = {
  file: 'Datei',
  class: 'Klasse',
  struct: 'Struct',
  function: 'Funktion',
  method: 'Methode',
  docs: 'Doku',
  other: 'Symbol',
}

const CONFIDENCE_COLORS: Record<CodeConfidence, string> = {
  EXTRACTED: '#f28db2',
  INFERRED: '#ffd9a8',
  AMBIGUOUS: '#8fc8ff',
}

type CodeSceneNode = CodeGraphNode & SceneNode

function computeCodeHighlight(data: CodeGraphData, startId: string): Highlight {
  const nodes = new Set<string>([startId])
  const edges = new Set<string>()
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

function formatLocation(n: CodeGraphNode): string {
  return [n.source_file, n.source_location].filter(Boolean).join(':')
}

export default function CodeGraphView({ id }: { id: string }) {
  const [reloadSeq, setReloadSeq] = useState(0)
  const [result, setResult] = useState<{ id: string; seq: number; data?: CodeGraphData; error?: string } | null>(null)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [settling, setSettling] = useState(false)
  const centerRef = useRef(() => {})

  useEffect(() => {
    let cancelled = false
    api
      .codeGraph(id, 5000)
      .then((data) => {
        if (!cancelled) setResult({ id, seq: reloadSeq, data })
      })
      .catch((e: Error) => {
        if (!cancelled) setResult({ id, seq: reloadSeq, error: e.message })
      })
    return () => {
      cancelled = true
    }
  }, [id, reloadSeq])

  const current = result?.id === id && result.seq === reloadSeq ? result : null
  const loading = current === null
  const data = current?.data ?? null
  const error = current?.error ?? ''

  const sceneNodes: CodeSceneNode[] = useMemo(
    () =>
      (data?.nodes ?? []).map((n) => ({
        ...n,
        detail: formatLocation(n) || undefined,
      })),
    [data],
  )

  const nodeById = useMemo(() => new Map(sceneNodes.map((n) => [n.id, n])), [sceneNodes])
  const selected = selectedId ? (nodeById.get(selectedId) ?? null) : null

  const reload = useCallback(() => {
    setSelectedId(null)
    setReloadSeq((s) => s + 1)
  }, [])

  const centerView = useCallback(() => {
    setSelectedId(null)
    centerRef.current()
  }, [])

  const handleSelect = useCallback((n: CodeSceneNode | null) => {
    setSelectedId(n?.id ?? null)
  }, [])

  const highlight = useMemo(
    () => (data && selected ? computeCodeHighlight(data, selected.id) : null),
    [data, selected],
  )

  const style = useCallback(
    (n: CodeSceneNode, puffEvery: number): NodeStyle => nodeStyleForHighlight(n.id, highlight, puffEvery),
    [highlight],
  )

  const linkColor = useCallback((e: CodeGraphEdge) => CONFIDENCE_COLORS[e.confidence] ?? '#b9bccb', [])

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
  const location = selected ? formatLocation(selected) : ''
  const shortCommit = data?.graph.built_at_commit ? data.graph.built_at_commit.slice(0, 7) : ''

  return (
    <div className="graph-page">
      <div className="graph-topbar">
        <button
          type="button"
          className="graph-back"
          onClick={() => navigate({ page: 'graph' })}
          aria-label="Zurück zum Hauptgraph"
          title="Zurück zum Hauptgraph"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <polyline points="15 18 9 12 15 6" />
          </svg>
          <span>Hauptgraph</span>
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
                    onClick={() => item.target && setSelectedId(item.target.id)}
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
