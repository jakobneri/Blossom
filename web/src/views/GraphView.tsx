// 3D-Graph (Spec §14): 3d-force-graph rendert, das Layout rechnet ein Web Worker.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import ForceGraph3D, { type ConfigOptions, type ForceGraph3DInstance } from '3d-force-graph'
import { api, type Graph, type GraphNode, type NodeKind } from '../api.ts'
import { navigate, type Route } from '../router.ts'
import type { LayoutRequest, LayoutUpdate } from '../graph/layout.worker.ts'
import { TopicOverlay, applyNodeStyle, glowLinkMaterial, nodeObject, puffStride, type NodeStyle } from '../graph/nebula.ts'

type N = GraphNode & { x?: number; y?: number; z?: number; fx?: number; fy?: number; fz?: number; __threeObj?: THREE.Object3D }
type L = { source: string | N; target: string | N; relation: string; weight: number }
import type * as THREE from 'three'

const LINK_COLORS: Record<string, string> = {
  links_to: '#f28db2',
  mentions: '#ffd9a8',
  similar: '#8fc8ff',
  tagged: '#6f7387',
}
const KIND_LABELS: Record<NodeKind, string> = {
  note: 'Notiz',
  knowledge: 'Agent-Wissen',
  entity: 'Entität',
  tag: 'Tag',
}
// Die Themenwolken tragen die Farbe, die Formen bleiben hell.
const NODE_LIGHT = '#fbd3e0'
const NODE_SELECTED = '#ffffff'
const FIXED_LAYERS = 'notes,knowledge,entities'

// Die Typen von 3d-force-graph kennen keine eigenen Knotentypen im Konstruktor.
const Graph3D = ForceGraph3D as unknown as new (el: HTMLElement, o?: ConfigOptions) => ForceGraph3DInstance<N, L>

const escapeHtml = (s: string) =>
  s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!)

function routeOf(n: GraphNode): Route | null {
  if (n.kind === 'note') return { page: 'note', id: n.id }
  if (n.kind === 'entity') return { page: 'entity', id: n.id }
  if (n.kind === 'knowledge') return { page: 'knowledge', focus: n.id }
  return null
}

const edgeKey = (a: string, b: string, relation: string) => (a < b ? `${a}|${b}|${relation}` : `${b}|${a}|${relation}`)

interface Highlight {
  selectedId: string
  nodes: Set<string>
  edges: Set<string>
}

/**
 * Findet alle mit `startId` tatsächlich zusammenhängenden Knoten (max. 2 Hops):
 * - Hop 1: alle direkten Nachbarn und anliegenden Kanten des gewählten Knotens
 *   (alle expliziten wie `links_to`, `mentions`, … sowie alle `similar`-Kanten,
 *   auch über Themengrenzen hinweg).
 * - Hop 2 („über eine Node hinweg“): weiter über explizite `links_to`-Notizen
 *   und spezifische Entitäten (<= 6 Kanten), sowie von starken `similar`-Nachbarn
 *   im selben Thema (Top 2 über Schwellenwert) über `links_to`, nicht jedoch über
 *   Mega-Hub-Entitäten oder `similar`-Ketten.
 */
function computeHighlight(graph: Graph, startId: string): Highlight {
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
  for (const [u, list] of sameClusterSimAdj) {
    list.sort((a, b) => b.weight - a.weight)
    for (const item of list.slice(0, 2)) {
      if (item.weight >= thresh) topSim.add(edgeKey(u, item.to, 'similar'))
    }
  }

  const nodes = new Set<string>([startId])
  const edges = new Set<string>()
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

  const MAX_HUB_DEG = 6
  for (const { id: v, relation: r1, expandSim } of hop1) {
    const vKind = nodeById.get(v)?.kind
    if (r1 === 'similar') {
      if (!expandSim) continue
      for (const w of explicitAdj.get(v) ?? []) {
        if (w.relation === 'links_to') {
          nodes.add(w.to)
          edges.add(edgeKey(v, w.to, w.relation))
        }
      }
    } else if (vKind === 'entity') {
      if ((explicitDeg.get(v) ?? 0) <= MAX_HUB_DEG) {
        for (const w of explicitAdj.get(v) ?? []) {
          nodes.add(w.to)
          edges.add(edgeKey(v, w.to, w.relation))
        }
      }
    } else if (r1 === 'links_to') {
      for (const w of explicitAdj.get(v) ?? []) {
        const wKind = nodeById.get(w.to)?.kind
        if (w.relation === 'links_to' || (wKind === 'entity' && (explicitDeg.get(w.to) ?? 0) <= MAX_HUB_DEG)) {
          nodes.add(w.to)
          edges.add(edgeKey(v, w.to, w.relation))
        }
      }
    }
  }

  return { selectedId: startId, nodes, edges }
}

export default function GraphView() {
  const [reloadSeq, setReloadSeq] = useState(0)
  const [result, setResult] = useState<{ seq: number; graph?: Graph; error?: string } | null>(null)
  const [selected, setSelected] = useState<N | null>(null)
  const [settling, setSettling] = useState(false)
  const centerRef = useRef(() => {})

  useEffect(() => {
    let cancelled = false
    api
      .graph({ layers: FIXED_LAYERS, limit: 5000 })
      .then((graph) => {
        if (!cancelled) setResult({ seq: reloadSeq, graph })
      })
      .catch((e: Error) => {
        if (!cancelled) setResult({ seq: reloadSeq, error: e.message })
      })
    return () => {
      cancelled = true
    }
  }, [reloadSeq])

  const current = result?.seq === reloadSeq ? result : null
  const loading = current === null
  const data = current?.graph ?? null
  const error = current?.error ?? ''

  const reload = useCallback(() => {
    setSelected(null)
    setReloadSeq((s) => s + 1)
  }, [])

  const centerView = useCallback(() => {
    setSelected(null)
    centerRef.current()
  }, [])

  const highlight = useMemo(
    () => (data && selected ? computeHighlight(data, selected.id) : null),
    [data, selected],
  )

  const style = useCallback(
    (n: N, puffEvery: number): NodeStyle => {
      if (!highlight) return { color: NODE_LIGHT, dim: false, bright: false, scale: 1, puffEvery }
      if (n.id === highlight.selectedId) {
        return { color: NODE_SELECTED, dim: false, bright: true, scale: 1.3, puffEvery }
      }
      if (highlight.nodes.has(n.id)) {
        return { color: NODE_LIGHT, dim: false, bright: true, scale: 1.08, puffEvery }
      }
      return { color: NODE_LIGHT, dim: true, bright: false, scale: 0.9, puffEvery }
    },
    [highlight],
  )

  return (
    <div className="graph-page">
      <div className="graph-controls">
        {settling && <small className="graph-pill muted">Layout …</small>}
        {data?.truncated && <small className="graph-pill warn">Auf 5.000 Knoten begrenzt</small>}
        <button
          type="button"
          className={`graph-reload${loading || settling ? ' spinning' : ''}`}
          onClick={reload}
          disabled={loading}
          aria-label="Graph neu laden"
          title="Graph neu laden"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="M21 12a9 9 0 1 1-2.64-6.36" />
            <polyline points="21 3 21 9 15 9" />
          </svg>
        </button>
      </div>
      {error && <p className="error pad">{error}</p>}
      {!data && !error && <p className="muted pad">Lädt …</p>}
      {data && data.nodes.length === 0 && <p className="muted pad">Noch keine Knoten vorhanden.</p>}
      {data && data.nodes.length > 0 && (
        <Scene graph={data} style={style} highlight={highlight} onSelect={setSelected} onSettling={setSettling} centerRef={centerRef} />
      )}
      {data && data.nodes.length > 0 && (
        <button
          type="button"
          className="graph-center"
          onClick={centerView}
          aria-label="Ansicht zentrieren"
          title="Ansicht zentrieren"
        >
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <circle cx="12" cy="12" r="3" />
            <path d="M12 2v4M12 18v4M2 12h4M18 12h4" />
          </svg>
        </button>
      )}
      {selected && (
        <div className="graph-card">
          <span className={`kind kind-${selected.kind}`}>{KIND_LABELS[selected.kind]}</span>
          <strong>{selected.label}</strong>
          {selected.detail && <small className="muted">{selected.detail}</small>}
          {selected.cluster != null && data?.clusters[selected.cluster] && (
            <small className="muted">Thema: {data.clusters[selected.cluster].label}</small>
          )}
          <small className="muted">
            {selected.degree} Verbindungen
            {highlight && highlight.nodes.size > 1 ? ` · ${highlight.nodes.size - 1} im Verbund` : ''}
          </small>
          <div className="actions">
            {routeOf(selected) && (
              <button className="button primary small" onClick={() => navigate(routeOf(selected)!)}>
                Öffnen
              </button>
            )}
            <button className="button small ghost" onClick={() => setSelected(null)}>
              Schließen
            </button>
          </div>
        </div>
      )}
    </div>
  )
}

function Scene({
  graph,
  style,
  highlight,
  onSelect,
  onSettling,
  centerRef,
}: {
  graph: Graph
  style: (n: N, puffEvery: number) => NodeStyle
  highlight: Highlight | null
  onSelect: (n: N | null) => void
  onSettling: (b: boolean) => void
  centerRef: React.RefObject<() => void>
}) {
  const host = useRef<HTMLDivElement>(null)
  const fgRef = useRef<ForceGraph3DInstance<N, L> | null>(null)
  const overlay = useRef(new TopicOverlay())
  const styleRef = useRef(style)
  const highlightRef = useRef(highlight)
  const refresh = useRef(() => {})

  useEffect(() => {
    styleRef.current = style
    highlightRef.current = highlight
    refresh.current()
  }, [style, highlight])

  useEffect(() => {
    const el = host.current!
    const nodes: N[] = graph.nodes.map((n) => ({ ...n }))
    // Knotenobjekte statt IDs: ohne Link-Kraft löst 3d-force-graph IDs nicht selbst auf.
    const byId = new Map(nodes.map((n) => [n.id, n]))
    const links: L[] = graph.edges.flatMap((e) => {
      const source = byId.get(e.src)
      const target = byId.get(e.dst)
      return source && target ? [{ source, target, relation: e.relation, weight: e.weight }] : []
    })
    const big = nodes.length > 2000
    const baseLinkOpacity = big ? 0.1 : 0.18
    const puffEvery = puffStride(nodes)
    const object = (n: N) => nodeObject(n, styleRef.current(n, puffEvery))
    const fil = overlay.current

    const linkEndpointIds = (l: L) => ({
      src: typeof l.source === 'string' ? l.source : l.source.id,
      dst: typeof l.target === 'string' ? l.target : l.target.id,
    })
    const isActiveLink = (l: L) => {
      const h = highlightRef.current
      if (!h) return true
      const { src, dst } = linkEndpointIds(l)
      return h.edges.has(edgeKey(src, dst, l.relation))
    }

    const fg: ForceGraph3DInstance<N, L> = new Graph3D(el, { controlType: 'orbit' })
      .backgroundColor('rgba(0,0,0,0)')
      .width(el.clientWidth)
      .height(el.clientHeight)
      .showNavInfo(false)
      .nodeId('id')
      .nodeLabel((n) => `${escapeHtml(n.label)}${n.detail ? `<br><small>${escapeHtml(n.detail)}</small>` : ''}`)
      .nodeThreeObject(object)
      .linkVisibility(isActiveLink)
      .linkColor((l) => LINK_COLORS[l.relation] ?? '#b9bccb')
      .linkOpacity(baseLinkOpacity)
      // Haarlinien statt Zylinder: ruhiger und deutlich billiger.
      .linkWidth(0)
      .enableNodeDrag(false)
      // Kein Layout im Hauptthread: alle Kräfte aus, Positionen kommen vom Worker.
      .d3Force('link', null)
      .d3Force('charge', null)
      .d3Force('center', null)
      .cooldownTicks(1)
      .warmupTicks(0)
      .onNodeClick((n) => {
        onSelect(n)
        const nx = n.x ?? 0
        const ny = n.y ?? 0
        const nz = n.z ?? 0
        const cam = fg.cameraPosition()
        const dx = cam.x - nx
        const dy = cam.y - ny
        const dz = cam.z - nz
        const cur = Math.hypot(dx, dy, dz) || 1
        const dist = cur <= 95 ? cur : Math.max(95, Math.min(165, cur * 0.65))
        const s = dist / cur
        fg.cameraPosition({ x: nx + dx * s, y: ny + dy * s, z: nz + dz * s }, { x: nx, y: ny, z: nz }, 650)
      })
      .onBackgroundClick(() => onSelect(null))
      .graphData({ nodes, links })

    fgRef.current = fg
    centerRef.current = () => fg.zoomToFit(600, 60)
    fg.scene().add(fil.group)
    const names = graph.clusters.map((c) => c.label)
    const updateLabels = () => fil.updateLabels(fg.camera(), el.clientHeight, highlightRef.current !== null)
    const updateOverlay = () => {
      fil.update(nodes, graph.edges, highlightRef.current?.nodes ?? null, names)
      updateLabels()
    }
    const controls = fg.controls() as {
      addEventListener?: (type: 'change', fn: () => void) => void
      removeEventListener?: (type: 'change', fn: () => void) => void
    }
    controls.addEventListener?.('change', updateLabels)
    refresh.current = () => {
      const h = highlightRef.current
      for (const n of nodes) applyNodeStyle(n, styleRef.current(n, puffEvery))
      fg.linkVisibility((l) => isActiveLink(l))
        .linkWidth((l) => (h && isActiveLink(l) ? 1.0 : 0))
        .linkMaterial((l) => (h && isActiveLink(l) ? glowLinkMaterial : null))
        .linkColor((l) => (h ? '#ffffff' : (LINK_COLORS[l.relation] ?? '#b9bccb')))
        .linkOpacity(h ? 0.92 : baseLinkOpacity)
      fg.d3ReheatSimulation()
      updateOverlay()
    }
    const worker = new Worker(new URL('../graph/layout.worker.ts', import.meta.url), { type: 'module' })
    let fitted = false
    onSettling(true)
    worker.onmessage = (e: MessageEvent<LayoutUpdate>) => {
      const p = e.data.positions
      nodes.forEach((n, i) => {
        n.fx = n.x = p[i * 3]
        n.fy = n.y = p[i * 3 + 1]
        n.fz = n.z = p[i * 3 + 2]
      })
      fg.d3ReheatSimulation()
      updateOverlay()
      if (!fitted || e.data.done) {
        // Erst nach dem nächsten Engine-Tick, sonst misst zoomToFit alte Positionen.
        const ms = fitted ? 600 : 0
        setTimeout(() => fg.zoomToFit(ms, 60), 50)
        fitted = true
      }
      if (e.data.done) onSettling(false)
    }
    worker.postMessage({
      nodes: nodes.map((n) => ({ id: n.id, degree: n.degree, cluster: n.cluster })),
      center: graph.clusters.find((c) => c.center)?.id ?? null,
      links: graph.edges.map((e) => ({ source: e.src, target: e.dst, weight: e.weight })),
    } satisfies LayoutRequest)

    const resize = new ResizeObserver(() => {
      fg.width(el.clientWidth).height(el.clientHeight)
      updateLabels()
    })
    resize.observe(el)
    return () => {
      controls.removeEventListener?.('change', updateLabels)
      worker.terminate()
      resize.disconnect()
      fgRef.current = null
      centerRef.current = () => {}
      refresh.current = () => {}
      fg.scene().remove(fil.group)
      fil.clear()
      fg._destructor()
      el.replaceChildren()
      onSettling(false)
    }
  }, [graph, onSelect, onSettling, centerRef])

  return <div className="graph-canvas" ref={host} />
}
