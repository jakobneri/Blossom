// 3D-Hauptgraph (Spec §14): Notizen, Wissen, Entitäten und Code-Graphen in fester Ansicht.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, type Graph, type GraphNode, type NodeKind, type SettingsValues } from '../api.ts'
import { Garden } from '../graph/Garden.tsx'
import { GraphCenterButton, GraphControls, Scene, type Highlight } from '../graph/Scene.tsx'
import GraphConfigSidebar from '../components/GraphConfigSidebar.tsx'
import GraphNodeSheet from '../components/GraphNodeSheet.tsx'
import { SlidersIcon } from '../components/Icons.tsx'
import { edgeKey, nodeStyleForHighlight, type NodeStyle } from '../graph/nebula.ts'
import { useI18n, type TranslationKey } from '../i18n.tsx'
import { navigate, type Route } from '../router.ts'
import { graphMaxNodes, useSettings } from '../settings.tsx'

const KIND_KEYS: Record<NodeKind, TranslationKey> = {
  note: 'graph.kindNote',
  knowledge: 'graph.kindKnowledge',
  entity: 'graph.kindEntity',
  tag: 'graph.kindTag',
  code: 'graph.kindCode',
}
const FIXED_LAYERS = 'notes,knowledge,entities,code'

type GraphMode = 'graph' | 'garden'
const MODE_KEY = 'blossom.graphMode'
function loadMode(): GraphMode {
  try {
    return localStorage.getItem(MODE_KEY) === 'garden' ? 'garden' : 'graph'
  } catch {
    return 'graph'
  }
}

function routeOf(n: GraphNode): Route | null {
  if (n.kind === 'note') return { page: 'note', id: n.id }
  if (n.kind === 'entity') return { page: 'entity', id: n.id }
  if (n.kind === 'knowledge') return { page: 'knowledge', focus: n.id }
  if (n.kind === 'code') return { page: 'code', id: n.id }
  return null
}

/**
 * Findet alle mit `startId` tatsächlich zusammenhängenden Knoten (max. 2 Hops):
 * - Hop 1: alle direkten Nachbarn und anliegenden Kanten des gewählten Knotens
 *   (alle expliziten wie `links_to`, `mentions`, `about`, … sowie alle `similar`-Kanten,
 *   auch über Themengrenzen hinweg).
 * - Hop 2 („über eine Node hinweg“): weiter über explizite `links_to`-Notizen
 *   und spezifische Entitäten (<= 6 Kanten), sowie von starken `similar`-Nachbarn
 *   im selben Thema (Top 2 über Schwellenwert) über `links_to`, nicht jedoch über
 *   Mega-Hub-Entitäten oder `similar`-Ketten.
 */
function computeHighlight(
  graph: Graph,
  startId: string,
  interaction: SettingsValues['graph']['interaction'],
): Highlight {
  const depth = Math.max(0, Math.min(3, interaction.highlight_depth))
  const nodes = new Set<string>([startId])
  const edges = new Set<string>()
  if (depth === 0) return { selectedId: startId, nodes, edges }

  const nodeById = new Map(graph.nodes.map((n) => [n.id, n]))
  const explicitDeg = new Map<string, number>()
  const explicitAdj = new Map<string, { to: string; relation: string }[]>()
  const sameClusterSimAdj = new Map<string, { to: string; weight: number }[]>()
  const allSimNeighbors: string[] = []

  let lo = Infinity
  let hi = -Infinity
  for (const e of graph.edges) {
    if (e.relation === 'similar') {
      if (e.weight < lo) lo = e.weight
      if (e.weight > hi) hi = e.weight
      if (e.src === startId) allSimNeighbors.push(e.dst)
      else if (e.dst === startId) allSimNeighbors.push(e.src)
      const a = nodeById.get(e.src)?.cluster
      const b = nodeById.get(e.dst)?.cluster
      if (a != null && b != null && a !== b) continue
      const sa = sameClusterSimAdj.get(e.src) ?? []
      sa.push({ to: e.dst, weight: e.weight })
      sameClusterSimAdj.set(e.src, sa)
      const sb = sameClusterSimAdj.get(e.dst) ?? []
      sb.push({ to: e.src, weight: e.weight })
      sameClusterSimAdj.set(e.dst, sb)
    } else {
      explicitDeg.set(e.src, (explicitDeg.get(e.src) ?? 0) + 1)
      explicitDeg.set(e.dst, (explicitDeg.get(e.dst) ?? 0) + 1)
      const ea = explicitAdj.get(e.src) ?? []
      ea.push({ to: e.dst, relation: e.relation })
      explicitAdj.set(e.src, ea)
      const eb = explicitAdj.get(e.dst) ?? []
      eb.push({ to: e.src, relation: e.relation })
      explicitAdj.set(e.dst, eb)
    }
  }

  const span = hi - lo
  const thresh = span < 1e-9 ? 0.85 : lo + 0.55 * span
  const topSim = new Set<string>()
  const simCount = Math.max(0, interaction.highlight_similar)
  for (const [u, list] of sameClusterSimAdj) {
    list.sort((a, b) => b.weight - a.weight)
    for (const item of list.slice(0, simCount)) {
      if (item.weight >= thresh) topSim.add(edgeKey(u, item.to, 'similar'))
    }
  }

  const hop1: { id: string; relation: string; expandSim: boolean }[] = []

  for (const next of explicitAdj.get(startId) ?? []) {
    nodes.add(next.to)
    edges.add(edgeKey(startId, next.to, next.relation))
    hop1.push({ id: next.to, relation: next.relation, expandSim: false })
  }
  for (const to of allSimNeighbors) {
    const key = edgeKey(startId, to, 'similar')
    nodes.add(to)
    edges.add(key)
    hop1.push({ id: to, relation: 'similar', expandSim: topSim.has(key) })
  }

  if (depth === 1) return { selectedId: startId, nodes, edges }

  const maxHubDeg = interaction.hub_limit
  const hop2Seeds: string[] = []
  for (const { id: v, relation: r1, expandSim } of hop1) {
    const vKind = nodeById.get(v)?.kind
    if (r1 === 'similar') {
      if (!expandSim) continue
      for (const w of explicitAdj.get(v) ?? []) {
        if (w.relation === 'links_to') {
          nodes.add(w.to)
          edges.add(edgeKey(v, w.to, w.relation))
          hop2Seeds.push(w.to)
        }
      }
    } else if (vKind === 'entity') {
      if ((explicitDeg.get(v) ?? 0) <= maxHubDeg) {
        for (const w of explicitAdj.get(v) ?? []) {
          nodes.add(w.to)
          edges.add(edgeKey(v, w.to, w.relation))
          hop2Seeds.push(w.to)
        }
      }
    } else if (r1 === 'links_to') {
      for (const w of explicitAdj.get(v) ?? []) {
        const wKind = nodeById.get(w.to)?.kind
        if (w.relation === 'links_to' || (wKind === 'entity' && (explicitDeg.get(w.to) ?? 0) <= maxHubDeg)) {
          nodes.add(w.to)
          edges.add(edgeKey(v, w.to, w.relation))
          hop2Seeds.push(w.to)
        }
      }
    }
  }

  if (depth >= 3) {
    for (const v of hop2Seeds) {
      const vKind = nodeById.get(v)?.kind
      if (vKind === 'entity' && (explicitDeg.get(v) ?? 0) > maxHubDeg) continue
      for (const w of explicitAdj.get(v) ?? []) {
        const wKind = nodeById.get(w.to)?.kind
        if (w.relation === 'links_to' || (wKind === 'entity' && (explicitDeg.get(w.to) ?? 0) <= maxHubDeg)) {
          nodes.add(w.to)
          edges.add(edgeKey(v, w.to, w.relation))
        }
      }
    }
  }

  return { selectedId: startId, nodes, edges }
}

export default function GraphView() {
  const { values } = useSettings()
  const { t } = useI18n()
  const [reloadSeq, setReloadSeq] = useState(0)
  const [result, setResult] = useState<{ seq: number; graph?: Graph; error?: string } | null>(null)
  const [selected, setSelected] = useState<GraphNode | null>(null)
  const [settling, setSettling] = useState(false)
  const [configOpen, setConfigOpen] = useState(false)
  const [wasdEnabled, setWasdEnabled] = useState(false)
  const [mode, setModeState] = useState<GraphMode>(loadMode)
  const garden = mode === 'garden'
  const centerRef = useRef(() => {})
  // Der Root-Knoten wird im Server bestimmt: bei Änderung neu laden.
  const rootSetting = values.graph.topics.root
  const maxNodes = graphMaxNodes(values.graph.interaction)

  useEffect(() => {
    let cancelled = false
    api
      .graph({ layers: FIXED_LAYERS, limit: maxNodes, topic_depth: 3 })
      .then((graph) => {
        if (!cancelled) setResult({ seq: reloadSeq, graph })
      })
      .catch((e: Error) => {
        if (!cancelled) setResult({ seq: reloadSeq, error: e.message })
      })
    return () => {
      cancelled = true
    }
  }, [reloadSeq, rootSetting, maxNodes])

  const current = result?.seq === reloadSeq ? result : null
  const loading = current === null
  const data = current?.graph ?? null
  const error = current?.error ?? ''

  const reload = useCallback(() => {
    setSelected(null)
    setReloadSeq((s) => s + 1)
  }, [])

  const setMode = useCallback((m: GraphMode) => {
    setModeState(m)
    setSelected(null)
    setSettling(false)
    try {
      localStorage.setItem(MODE_KEY, m)
    } catch {
      // Speichern der Vorliebe ist optional.
    }
  }, [])

  const centerView = useCallback(() => {
    setSelected(null)
    centerRef.current()
  }, [])

  const highlight = useMemo(
    () => (data && selected ? computeHighlight(data, selected.id, values.graph.interaction) : null),
    [data, selected, values.graph.interaction],
  )

  const style = useCallback(
    (n: GraphNode, puffEvery: number): NodeStyle =>
      nodeStyleForHighlight(n.id, highlight, puffEvery, values.graph.nodes, Boolean(n.expired)),
    [highlight, values.graph.nodes],
  )

  const clusterLabel =
    selected?.cluster != null ? data?.clusters.find((c) => c.id === selected.cluster)?.label : undefined
  const selectedRoute = selected ? routeOf(selected) : null

  return (
    <div className="graph-page has-config-sidebar">
      <div className="graph-stage">
        <GraphControls settling={settling && !garden} truncated={data?.truncated} loading={loading} onReload={reload}>
          <div className="graph-mode" role="group" aria-label={t('graph.modeAria')}>
            {(['graph', 'garden'] as const).map((m) => (
              <button
                key={m}
                type="button"
                className={mode === m ? 'active' : ''}
                aria-pressed={mode === m}
                onClick={() => setMode(m)}
              >
                {t(m === 'graph' ? 'graph.modeGraph' : 'graph.modeGarden')}
              </button>
            ))}
          </div>
          {!garden && (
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
        {error && <p className="error pad">{error}</p>}
        {!data && !error && <p className="muted pad">{t('common.loading')}</p>}
        {data && data.nodes.length === 0 && <p className="muted pad">{t('graph.noNodes')}</p>}
        {data && data.nodes.length > 0 && garden && (
          <Garden
            nodes={data.nodes}
            edges={data.edges}
            clusters={data.clusters}
            root={data.root ?? null}
            highlight={highlight}
            selectedId={selected?.id ?? null}
            onSelect={setSelected}
            centerRef={centerRef}
          />
        )}
        {data && data.nodes.length > 0 && !garden && (
          <Scene
            nodes={data.nodes}
            edges={data.edges}
            clusters={data.clusters}
            style={style}
            highlight={highlight}
            onSelect={setSelected}
            onSettling={setSettling}
            centerRef={centerRef}
            root={data.root ?? null}
            wasdEnabled={wasdEnabled}
          />
        )}
        {data && data.nodes.length > 0 && (
          <GraphCenterButton
            onCenter={centerView}
            wasdEnabled={wasdEnabled}
            onToggleWasd={garden ? undefined : () => setWasdEnabled((v) => !v)}
          />
        )}
        {selected && (() => {
          const connText = `${
            selected.degree === 1 ? t('graph.oneConn') : t('graph.manyConns', { count: selected.degree })
          }${highlight && highlight.nodes.size > 1 ? t('graph.inCluster', { count: highlight.nodes.size - 1 }) : ''}`
          const compactMeta = selected.detail ? `${selected.detail} · ${connText}` : connText
          const hasDetails = Boolean(selected.detail || selected.expired || clusterLabel)
          return (
            <GraphNodeSheet
              nodeKey={selected.id}
              kindClass={`kind-${selected.kind}`}
              kindLabel={t(KIND_KEYS[selected.kind])}
              title={selected.label}
              metaLine={connText}
              compactMeta={compactMeta}
              action={
                selectedRoute
                  ? {
                      label: selected.kind === 'code' ? t('graph.openCodeGraph') : t('graph.openPage'),
                      onClick: () => navigate(selectedRoute),
                    }
                  : null
              }
              onClose={() => setSelected(null)}
            >
              {hasDetails ? (
                <>
                  {selected.detail && <small className="muted">{selected.detail}</small>}
                  {selected.expired && <small className="muted">{t('graph.expired')}</small>}
                  {clusterLabel && <small className="muted">{t('graph.topic', { label: clusterLabel })}</small>}
                </>
              ) : null}
            </GraphNodeSheet>
          )
        })()}
      </div>
      <GraphConfigSidebar open={configOpen && !garden} onClose={() => setConfigOpen(false)} />
    </div>
  )
}
