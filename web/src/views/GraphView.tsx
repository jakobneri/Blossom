// 3D-Graph (Spec §14): 3d-force-graph rendert, das Layout rechnet ein Web Worker.
// Eine feste Ansicht ohne Filter: Notizen, Wissen und Entitäten, Themen als Wolken.
import { useCallback, useEffect, useRef, useState } from 'react'
import ForceGraph3D, { type ConfigOptions, type ForceGraph3DInstance } from '3d-force-graph'
import { api, type Graph, type GraphNode, type NodeKind } from '../api.ts'
import { navigate, type Route } from '../router.ts'
import type { LayoutRequest, LayoutUpdate } from '../graph/layout.worker.ts'
import { TopicOverlay, nodeObject, puffStride, type NodeStyle } from '../graph/nebula.ts'
import { related } from '../graph/highlight.ts'

type N = GraphNode & { x?: number; y?: number; z?: number; fx?: number; fy?: number; fz?: number }
type L = { source: string | N; target: string | N; relation: string; weight: number }

const LINK_COLORS: Record<string, string> = {
  links_to: '#f28db2',
  mentions: '#ffd9a8',
  similar: '#8fc8ff',
  tagged: '#6f7387',
}
// Die Wolken tragen das Thema, die Formen bleiben hell.
const NODE_LIGHT = '#fbd3e0'
const KIND_LABEL: Record<NodeKind, string> = {
  note: 'Notiz',
  knowledge: 'Agent-Wissen',
  entity: 'Entität',
  tag: 'Tag',
}
const LAYERS = 'notes,knowledge,entities'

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

export default function GraphView() {
  const [reload, setReload] = useState(0)
  const [result, setResult] = useState<{ key: number; graph?: Graph; error?: string } | null>(null)
  const [selected, setSelected] = useState<N | null>(null)
  const [settling, setSettling] = useState(false)

  useEffect(() => {
    api
      .graph({ layers: LAYERS, limit: 5000 })
      .then((graph) => setResult({ key: reload, graph }))
      .catch((e: Error) => setResult({ key: reload, error: e.message }))
  }, [reload])
  // Beim Neuladen bleibt der alte Graph stehen, bis der neue da ist.
  const data = result?.graph ?? null
  const error = result?.error ?? ''
  const loading = result?.key !== reload

  const select = useCallback((n: N | null) => setSelected(n), [])

  return (
    <div className="graph-page">
      {error && <p className="error pad">{error}</p>}
      {!data && !error && <p className="muted pad">Lädt …</p>}
      {data && data.nodes.length === 0 && <p className="muted pad">Noch keine Knoten.</p>}
      {data && data.nodes.length > 0 && <Scene graph={data} onSelect={select} onSettling={setSettling} />}
      <div className="graph-status">
        {(settling || loading) && data && <small className="muted">{loading ? 'Lädt …' : 'Layout …'}</small>}
        {data?.truncated && <small className="warn">Auf 5.000 Knoten begrenzt</small>}
        <button
          className={`graph-reload${loading ? ' spinning' : ''}`}
          onClick={() => {
            setSelected(null)
            setReload((r) => r + 1)
          }}
          aria-label="Neu laden"
          title="Neu laden"
          disabled={loading && !!data}
        >
          <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
            <path
              d="M20 12a8 8 0 1 1-2.34-5.66M20 4v4.5h-4.5"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        </button>
      </div>
      {selected && (
        <div className="graph-card">
          <span className={`kind kind-${selected.kind}`}>{KIND_LABEL[selected.kind]}</span>
          <strong>{selected.label}</strong>
          {selected.detail && <small className="muted">{selected.detail}</small>}
          {selected.cluster != null && data?.clusters[selected.cluster] && (
            <small className="muted">Thema: {data.clusters[selected.cluster].label}</small>
          )}
          <small className="muted">{selected.degree} Verbindungen</small>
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
  onSelect,
  onSettling,
}: {
  graph: Graph
  onSelect: (n: N | null) => void
  onSettling: (b: boolean) => void
}) {
  const host = useRef<HTMLDivElement>(null)
  const overlay = useRef(new TopicOverlay())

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
    const puffEvery = puffStride(nodes)
    // Angetippter Knoten und was mit ihm zusammenhängt; leer = alles normal.
    let lit: Set<string> | null = null
    const degree = new Map(nodes.map((n) => [n.id, n.degree]))
    const style = (n: N): NodeStyle => ({ color: NODE_LIGHT, dim: lit !== null && !lit.has(n.id), puffEvery, focus: null })
    const object = (n: N) => nodeObject(n, style(n))
    const endpoint = (x: string | N) => (typeof x === 'string' ? x : x.id)
    const fil = overlay.current

    const fg: ForceGraph3DInstance<N, L> = new Graph3D(el, { controlType: 'orbit' })
      .backgroundColor('rgba(0,0,0,0)')
      .width(el.clientWidth)
      .height(el.clientHeight)
      .showNavInfo(false)
      .nodeId('id')
      .nodeLabel((n) => `${escapeHtml(n.label)}${n.detail ? `<br><small>${escapeHtml(n.detail)}</small>` : ''}`)
      .nodeThreeObject(object)
      .linkColor((l) => LINK_COLORS[l.relation] ?? '#b9bccb')
      .linkOpacity(big ? 0.1 : 0.18)
      .linkVisibility((l) => lit === null || (lit.has(endpoint(l.source)) && lit.has(endpoint(l.target))))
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
        const next = related(n.id, graph.edges, degree)
        setLit(next)
        // Kamera auf den Knoten und seine Verwandten, nicht hinein in die Wolke.
        fg.zoomToFit(800, 80, (m) => next.has(m.id))
      })
      .onBackgroundClick(() => {
        onSelect(null)
        setLit(null)
      })
      .graphData({ nodes, links })

    fg.scene().add(fil.group)
    const names = graph.clusters.map((c) => c.label)
    const updateOverlay = () => fil.update(nodes, graph.edges, null, names)
    // Hervorheben ohne neues Layout: Knotenobjekte und Kanten-Sichtbarkeit neu setzen.
    function setLit(next: Set<string> | null) {
      lit = next
      fg.nodeThreeObject(object)
      fg.linkVisibility(fg.linkVisibility())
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
      links: graph.edges.map((e) => ({ source: e.src, target: e.dst, weight: e.weight })),
    } satisfies LayoutRequest)

    const resize = new ResizeObserver(() => fg.width(el.clientWidth).height(el.clientHeight))
    resize.observe(el)
    return () => {
      worker.terminate()
      resize.disconnect()
      fg.scene().remove(fil.group)
      fil.group.clear()
      fg._destructor()
      el.replaceChildren()
      onSettling(false)
    }
  }, [graph, onSelect, onSettling])

  return <div className="graph-canvas" ref={host} />
}
