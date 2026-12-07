// 3D-Graph (Spec §14): 3d-force-graph rendert, das Layout rechnet ein Web Worker.
import { useEffect, useMemo, useRef, useState } from 'react'
import ForceGraph3D, { type ConfigOptions, type ForceGraph3DInstance } from '3d-force-graph'
import { api, type Graph, type GraphNode, type NodeKind } from '../api.ts'
import { navigate, type Route } from '../router.ts'
import type { LayoutRequest, LayoutUpdate } from '../graph/layout.worker.ts'

type N = GraphNode & { x?: number; y?: number; z?: number; fx?: number; fy?: number; fz?: number }
type L = { source: string | N; target: string | N; relation: string; weight: number }

const COLORS: Record<NodeKind, string> = {
  note: '#f28db2',
  knowledge: '#8fc8ff',
  entity: '#ffd9a8',
  tag: '#9aa0b5',
}
const LINK_COLORS: Record<string, string> = {
  links_to: '#f28db2',
  mentions: '#ffd9a8',
  similar: '#8fc8ff',
  tagged: '#6f7387',
}
const LAYERS: { kind: NodeKind; key: string; label: string }[] = [
  { kind: 'note', key: 'notes', label: 'Notizen' },
  { kind: 'knowledge', key: 'knowledge', label: 'Agent-Wissen' },
  { kind: 'entity', key: 'entities', label: 'Entitäten' },
  { kind: 'tag', key: 'tags', label: 'Tags' },
]
const SINCE: { label: string; days: number }[] = [
  { label: 'Alle Zeiten', days: 0 },
  { label: 'Letzte 7 Tage', days: 7 },
  { label: 'Letzte 30 Tage', days: 30 },
  { label: 'Letztes Jahr', days: 365 },
]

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
  const [layers, setLayers] = useState(['notes', 'knowledge', 'entities'])
  const [path, setPath] = useState('')
  const [tags, setTags] = useState('')
  const [days, setDays] = useState(0)
  const [query, setQuery] = useState({ path: '', tags: '' })
  const [result, setResult] = useState<{ key: string; graph?: Graph; error?: string } | null>(null)
  const [selected, setSelected] = useState<N | null>(null)
  const [settling, setSettling] = useState(false)

  const key = JSON.stringify([layers, query, days])
  useEffect(() => {
    api
      .graph({
        layers: layers.join(','),
        path: query.path || undefined,
        tags: query.tags || undefined,
        since: days ? Date.now() - days * 86400000 : undefined,
        limit: 5000,
      })
      .then((graph) => setResult({ key, graph }))
      .catch((e: Error) => setResult({ key, error: e.message }))
  }, [key, layers, query, days])
  const current = result?.key === key ? result : null
  const data = current?.graph ?? null
  const error = current?.error ?? ''

  const toggle = (key: string) =>
    setLayers((cur) => (cur.includes(key) ? cur.filter((k) => k !== key) : [...cur, key]))

  const counts = useMemo(() => {
    const c: Partial<Record<NodeKind, number>> = {}
    for (const n of data?.nodes ?? []) c[n.kind] = (c[n.kind] ?? 0) + 1
    return c
  }, [data])

  return (
    <div className="graph-page">
      <form
        className="graph-filters"
        onSubmit={(e) => {
          e.preventDefault()
          setQuery({ path: path.trim(), tags: tags.trim() })
        }}
      >
        {LAYERS.map((l) => (
          <label key={l.key} className="check layer">
            <input type="checkbox" checked={layers.includes(l.key)} onChange={() => toggle(l.key)} />
            <span className="dot" style={{ background: COLORS[l.kind] }} />
            {l.label}
            {counts[l.kind] ? <small className="muted"> {counts[l.kind]}</small> : null}
          </label>
        ))}
        <input placeholder="Ordner" value={path} onChange={(e) => setPath(e.target.value)} aria-label="Ordner" />
        <input placeholder="Tags, kommagetrennt" value={tags} onChange={(e) => setTags(e.target.value)} aria-label="Tags" />
        <select value={days} onChange={(e) => setDays(Number(e.target.value))} aria-label="Zeitraum">
          {SINCE.map((s) => (
            <option key={s.days} value={s.days}>
              {s.label}
            </option>
          ))}
        </select>
        <button className="button" type="submit">
          Filtern
        </button>
        {settling && <small className="muted">Layout wird berechnet …</small>}
        {data?.truncated && <small className="warn">Auf 5.000 Knoten begrenzt, bitte filtern.</small>}
      </form>
      {error && <p className="error pad">{error}</p>}
      {!data && !error && <p className="muted pad">Lädt …</p>}
      {data && data.nodes.length === 0 && <p className="muted pad">Keine Knoten für diese Auswahl.</p>}
      {data && data.nodes.length > 0 && <Scene graph={data} onSelect={setSelected} onSettling={setSettling} />}
      {selected && (
        <div className="graph-card">
          <span className={`kind kind-${selected.kind}`}>{LAYERS.find((l) => l.kind === selected.kind)?.label}</span>
          <strong>{selected.label}</strong>
          {selected.detail && <small className="muted">{selected.detail}</small>}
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

    const fg: ForceGraph3DInstance<N, L> = new Graph3D(el, { controlType: 'orbit' })
      .backgroundColor('rgba(0,0,0,0)')
      .width(el.clientWidth)
      .height(el.clientHeight)
      .showNavInfo(false)
      .nodeId('id')
      .nodeLabel((n) => `${escapeHtml(n.label)}${n.detail ? `<br><small>${escapeHtml(n.detail)}</small>` : ''}`)
      .nodeColor((n) => COLORS[n.kind])
      .nodeRelSize(3)
      .nodeVal((n) => 1 + Math.sqrt(n.degree) * 1.5)
      .nodeResolution(big ? 4 : 10)
      .nodeOpacity(0.95)
      .linkColor((l) => LINK_COLORS[l.relation] ?? '#b9bccb')
      .linkOpacity(0.35)
      .linkWidth((l) => (big ? 0 : 0.2 + Math.min(1, l.weight) * 0.6))
      .enableNodeDrag(false)
      // Kein Layout im Hauptthread: alle Kräfte aus, Positionen kommen vom Worker.
      .d3Force('link', null)
      .d3Force('charge', null)
      .d3Force('center', null)
      .cooldownTicks(1)
      .warmupTicks(0)
      .onNodeClick((n) => {
        onSelect(n)
        const d = 60
        const r = Math.hypot(n.x ?? 0, n.y ?? 0, n.z ?? 0) || 1
        const k = 1 + d / r
        fg.cameraPosition({ x: (n.x ?? 0) * k, y: (n.y ?? 0) * k, z: (n.z ?? 0) * k }, { x: n.x ?? 0, y: n.y ?? 0, z: n.z ?? 0 }, 800)
      })
      .onBackgroundClick(() => onSelect(null))
      .graphData({ nodes, links })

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
      if (!fitted || e.data.done) {
        // Erst nach dem nächsten Engine-Tick, sonst misst zoomToFit alte Positionen.
        const ms = fitted ? 600 : 0
        setTimeout(() => fg.zoomToFit(ms, 60), 50)
        fitted = true
      }
      if (e.data.done) onSettling(false)
    }
    worker.postMessage({
      nodes: nodes.map((n) => ({ id: n.id, degree: n.degree })),
      links: graph.edges.map((e) => ({ source: e.src, target: e.dst, weight: e.weight })),
    } satisfies LayoutRequest)

    const resize = new ResizeObserver(() => fg.width(el.clientWidth).height(el.clientHeight))
    resize.observe(el)
    return () => {
      worker.terminate()
      resize.disconnect()
      fg._destructor()
      el.replaceChildren()
      onSettling(false)
    }
  }, [graph, onSelect, onSettling])

  return <div className="graph-canvas" ref={host} />
}
