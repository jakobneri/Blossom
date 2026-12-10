// 3D-Code-Graph (Spec §14, ADR 0010, ADR 0011): Symbole und Abhängigkeiten eines Repos über die gemeinsame Scene.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  api,
  formatSymbolLocation,
  getSymbolLabel,
  type CodeConfidence,
  type CodeGraphEdge,
  type CodeGraphNode,
  type CodeGraphView as CodeGraphData,
  type CodeSymbolHit,
} from '../api.ts'
import CodeSymbolSearch from '../components/CodeSymbolSearch.tsx'
import GraphConfigSidebar from '../components/GraphConfigSidebar.tsx'
import GraphNodeSheet from '../components/GraphNodeSheet.tsx'
import { ChevronLeftIcon, SlidersIcon } from '../components/Icons.tsx'
import { embedded } from '../embed.ts'
import { GraphCenterButton, GraphControls, Scene, type Highlight, type SceneNode } from '../graph/Scene.tsx'
import { edgeKey, nodeStyleForHighlight, type NodeStyle } from '../graph/nebula.ts'
import { useI18n } from '../i18n.tsx'
import { navigate, type NavState } from '../router.ts'
import { graphMaxNodes, useSettings } from '../settings.tsx'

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
  const maxNodes = graphMaxNodes(values.graph.interaction)
  const { locale, t } = useI18n()
  const [reloadSeq, setReloadSeq] = useState(0)
  const [fetchFocus, setFetchFocus] = useState<string | undefined>(symbol)
  const [prevSymbol, setPrevSymbol] = useState<string | undefined>(symbol)
  const [flyRequest, setFlyRequest] = useState<{ key: string; seq: number } | null>(() =>
    symbol ? { key: symbol, seq: 1 } : null,
  )
  const [result, setResult] = useState<{ id: string; seq: number; data?: CodeGraphData; error?: string } | null>(null)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [settling, setSettling] = useState(false)
  const [configOpen, setConfigOpen] = useState(false)
  const [wasdEnabled, setWasdEnabled] = useState(false)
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
      .codeGraph(id, maxNodes, fetchFocus)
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
  }, [id, reloadSeq, fetchFocus, maxNodes])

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
  const backLabel = fromCodes ? t('codeGraph.allGraphs') : t('codeGraph.mainGraph')
  const backTitle = fromCodes ? t('codeGraph.backCodes') : t('codeGraph.backMain')

  return (
    <div className="graph-page has-config-sidebar">
      <div className="graph-stage">
        <div className="graph-topbar">
          <div className="graph-topbar-main">
            <button
              type="button"
              className="graph-back"
              onClick={() => navigate(backRoute)}
              aria-label={backTitle}
              title={backTitle}
            >
              <ChevronLeftIcon size={15} />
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
        <GraphControls settling={settling} truncated={data?.truncated} loading={loading} onReload={reload}>
          {!embedded && (
            <button
              type="button"
              className={`graph-icon-btn${configOpen ? ' active' : ''}`}
              onClick={() => setConfigOpen((o) => !o)}
              aria-label={configOpen ? t('graphConfig.closeTip') : t('graphConfig.openTip')}
              aria-expanded={configOpen}
              data-tip={configOpen ? t('graphConfig.closeTip') : t('graphConfig.openTip')}
              data-tip-pos="bottom-end"
            >
              <SlidersIcon size={16} />
            </button>
          )}
        </GraphControls>
        {error && <p className="error pad graph-msg">{error}</p>}
        {!data && !error && <p className="muted pad graph-msg">{t('common.loading')}</p>}
        {data && sceneNodes.length === 0 && <p className="muted pad graph-msg">{t('codeGraph.emptySymbols')}</p>}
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
            wasdEnabled={wasdEnabled}
          />
        )}
        {data && sceneNodes.length > 0 && (
          <GraphCenterButton
            onCenter={centerView}
            wasdEnabled={wasdEnabled}
            onToggleWasd={!embedded ? () => setWasdEnabled((v) => !v) : undefined}
          />
        )}
        {selected && (() => {
          const connText = `${
            selected.degree === 1 ? t('graph.oneConn') : t('graph.manyConns', { count: selected.degree })
          }${highlight && highlight.nodes.size > 1 ? t('codeGraph.directConns', { count: highlight.nodes.size - 1 }) : ''}`
          const compactMeta = location ? `${location} · ${connText}` : connText
          const hasDetails = Boolean(location || clusterLabel || incidentEdges.length > 0)
          return (
            <GraphNodeSheet
              nodeKey={selected.id}
              kindClass={`kind-${selected.kind}`}
              kindLabel={getSymbolLabel(selected.kind, locale)}
              title={selected.label}
              metaLine={connText}
              compactMeta={compactMeta}
              onClose={() => setSelectedId(null)}
            >
              {hasDetails ? (
                <>
                  {location && <code className="graph-loc">{location}</code>}
                  {clusterLabel && <small className="muted">{t('codeGraph.area', { label: clusterLabel })}</small>}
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
                </>
              ) : null}
            </GraphNodeSheet>
          )
        })()}
      </div>
      {!embedded && (
        <GraphConfigSidebar
          open={configOpen}
          onClose={() => setConfigOpen(false)}
          defaultOpenSections={{ 'code.shapes': true, 'graph.nodes': true }}
        />
      )}
    </div>
  )
}
