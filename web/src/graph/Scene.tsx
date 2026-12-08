// Wiederverwendbare 3D-Graph-Szene (Spec §14): 3d-force-graph rendert, Layout läuft im Web Worker.
import { useEffect, useRef } from 'react'
import ForceGraph3D, { type ConfigOptions, type ForceGraph3DInstance } from '3d-force-graph'
import * as THREE from 'three'
import type { LayoutRequest, LayoutUpdate } from './layout.worker.ts'
import {
  TopicOverlay,
  applyNodeStyle,
  edgeKey,
  glowLinkMaterial,
  nodeObject,
  puffStride,
  type NodeStyle,
  type ShapeKind,
} from './nebula.ts'

export interface SceneNode {
  id: string
  kind: ShapeKind
  label: string
  detail?: string | null
  degree: number
  cluster?: number | null
}

export interface SceneEdge {
  src: string
  dst: string
  relation: string
  weight: number
}

export interface SceneCluster {
  id: number
  size: number
  label: string
  center?: boolean
}

export interface Highlight {
  selectedId: string
  nodes: Set<string>
  edges: Set<string>
}

type PositionedNode<N extends SceneNode> = N & {
  x?: number
  y?: number
  z?: number
  fx?: number
  fy?: number
  fz?: number
  __threeObj?: THREE.Object3D
}

type LinkItem<N extends SceneNode, E extends SceneEdge> = E & {
  source: string | PositionedNode<N>
  target: string | PositionedNode<N>
}

// Die Typen von 3d-force-graph kennen keine eigenen Knotentypen im Konstruktor.
function createForceGraph<N extends SceneNode, E extends SceneEdge>(el: HTMLElement) {
  const Ctor = ForceGraph3D as unknown as new (
    el: HTMLElement,
    o?: ConfigOptions,
  ) => ForceGraph3DInstance<PositionedNode<N>, LinkItem<N, E>>
  return new Ctor(el, { controlType: 'orbit' })
}

const escapeHtml = (s: string) =>
  s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!)

const DEFAULT_LINK_COLORS: Record<string, string> = {
  links_to: '#f28db2',
  mentions: '#ffd9a8',
  similar: '#8fc8ff',
  tagged: '#6f7387',
  about: '#7fd6a4',
}

export function Scene<N extends SceneNode, E extends SceneEdge>({
  nodes: rawNodes,
  edges,
  clusters,
  style,
  highlight,
  linkColor,
  onSelect,
  onSettling,
  centerRef,
  focusRef,
}: {
  nodes: N[]
  edges: E[]
  clusters: SceneCluster[]
  style: (n: N, puffEvery: number) => NodeStyle
  highlight: Highlight | null
  linkColor?: (edge: E) => string
  onSelect: (n: N | null) => void
  onSettling: (b: boolean) => void
  centerRef: React.RefObject<() => void>
  focusRef?: React.RefObject<(id: string) => void>
}) {
  const host = useRef<HTMLDivElement>(null)
  const fgRef = useRef<ForceGraph3DInstance<PositionedNode<N>, LinkItem<N, E>> | null>(null)
  const overlay = useRef(new TopicOverlay())
  const styleRef = useRef(style)
  const highlightRef = useRef(highlight)
  const linkColorRef = useRef(linkColor)
  const refresh = useRef(() => {})

  useEffect(() => {
    styleRef.current = style
    highlightRef.current = highlight
    linkColorRef.current = linkColor
    refresh.current()
  }, [style, highlight, linkColor])

  useEffect(() => {
    const el = host.current!
    const nodes: PositionedNode<N>[] = rawNodes.map((n) => ({ ...n }))
    // Knotenobjekte statt IDs: ohne Link-Kraft löst 3d-force-graph IDs nicht selbst auf.
    const byId = new Map(nodes.map((n) => [n.id, n]))
    const links: LinkItem<N, E>[] = edges.flatMap((e) => {
      const source = byId.get(e.src)
      const target = byId.get(e.dst)
      return source && target ? [{ ...e, source, target }] : []
    })
    const big = nodes.length > 2000
    const baseLinkOpacity = big ? 0.1 : 0.18
    const puffEvery = puffStride(nodes)
    const object = (n: PositionedNode<N>) => nodeObject(n, styleRef.current(n, puffEvery))
    const fil = overlay.current

    const linkEndpointIds = (l: LinkItem<N, E>) => ({
      src: typeof l.source === 'string' ? l.source : l.source.id,
      dst: typeof l.target === 'string' ? l.target : l.target.id,
    })
    const isActiveLink = (l: LinkItem<N, E>) => {
      const h = highlightRef.current
      if (!h) return true
      const { src, dst } = linkEndpointIds(l)
      return h.edges.has(edgeKey(src, dst, l.relation))
    }
    const baseColor = (l: LinkItem<N, E>) =>
      linkColorRef.current ? linkColorRef.current(l) : (DEFAULT_LINK_COLORS[l.relation] ?? '#b9bccb')

    let settlingNow = true
    let pendingFocusId: string | null = null

    const fg = createForceGraph<N, E>(el)
      .backgroundColor('rgba(0,0,0,0)')
      .width(el.clientWidth)
      .height(el.clientHeight)
      .showNavInfo(false)
      .nodeId('id')
      .nodeLabel((n) => `${escapeHtml(n.label)}${n.detail ? `<br><small>${escapeHtml(n.detail)}</small>` : ''}`)
      .nodeThreeObject(object)
      .linkVisibility(isActiveLink)
      .linkColor(baseColor)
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

    const flyToNode = (n: PositionedNode<N>) => {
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
    }

    fg.onNodeClick((n) => {
      pendingFocusId = null
      onSelect(n)
      flyToNode(n)
    })
      .onBackgroundClick(() => {
        pendingFocusId = null
        onSelect(null)
      })
      .graphData({ nodes, links })

    fgRef.current = fg
    centerRef.current = () => {
      pendingFocusId = null
      fg.zoomToFit(600, 60)
    }
    if (focusRef) {
      focusRef.current = (id: string) => {
        const node = byId.get(id)
        if (!node) return
        if (node.x != null) flyToNode(node)
        if (settlingNow) pendingFocusId = id
      }
    }

    const canvasHost = el as HTMLDivElement & {
      __nodeScreenPos?: (id: string) => { x: number; y: number } | null
    }
    canvasHost.__nodeScreenPos = (id: string) => {
      const node = byId.get(id)
      if (!node) return null
      const cam = fg.camera()
      cam.updateMatrixWorld()
      const world = new THREE.Vector3(node.x ?? 0, node.y ?? 0, node.z ?? 0)
      if (node.__threeObj) {
        node.__threeObj.updateWorldMatrix(true, false)
        node.__threeObj.getWorldPosition(world)
      }
      const v = world.project(cam)
      const rect = el.getBoundingClientRect()
      return {
        x: rect.left + ((v.x + 1) / 2) * rect.width,
        y: rect.top + ((-v.y + 1) / 2) * rect.height,
      }
    }

    fg.scene().add(fil.group)
    const names = new Map(clusters.map((c) => [c.id, c.label]))
    const updateLabels = () => fil.updateLabels(fg.camera(), el.clientHeight, highlightRef.current !== null)
    const updateOverlay = () => {
      fil.update(nodes, edges, highlightRef.current?.nodes ?? null, names)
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
        .linkColor((l) => (h ? '#ffffff' : baseColor(l)))
        .linkOpacity(h ? 0.92 : baseLinkOpacity)
      fg.d3ReheatSimulation()
      updateOverlay()
    }
    const worker = new Worker(new URL('./layout.worker.ts', import.meta.url), { type: 'module' })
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
      const wasFitted = fitted
      if (!fitted || e.data.done) {
        // Erst nach dem nächsten Engine-Tick, sonst misst zoomToFit alte Positionen.
        const ms = fitted ? 600 : 0
        if (!pendingFocusId) {
          setTimeout(() => {
            if (!pendingFocusId) fg.zoomToFit(ms, 60)
          }, 50)
        }
        fitted = true
      }
      if (!wasFitted && pendingFocusId && !e.data.done) {
        const target = byId.get(pendingFocusId)
        if (target) setTimeout(() => flyToNode(target), 50)
      }
      if (e.data.done) {
        settlingNow = false
        onSettling(false)
        if (pendingFocusId) {
          const target = byId.get(pendingFocusId)
          pendingFocusId = null
          if (target) setTimeout(() => flyToNode(target), 50)
        }
      }
    }
    worker.postMessage({
      nodes: nodes.map((n) => ({ id: n.id, degree: n.degree, cluster: n.cluster })),
      center: clusters.find((c) => c.center)?.id ?? null,
      links: edges.map((e) => ({ source: e.src, target: e.dst, weight: e.weight })),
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
      delete canvasHost.__nodeScreenPos
      fgRef.current = null
      centerRef.current = () => {}
      if (focusRef) focusRef.current = () => {}
      refresh.current = () => {}
      fg.scene().remove(fil.group)
      fil.clear()
      fg._destructor()
      el.replaceChildren()
      onSettling(false)
    }
  }, [rawNodes, edges, clusters, onSelect, onSettling, centerRef, focusRef])

  return <div className="graph-canvas" ref={host} />
}

export function GraphControls({
  settling,
  truncated,
  loading,
  onReload,
}: {
  settling: boolean
  truncated?: boolean
  loading: boolean
  onReload: () => void
}) {
  return (
    <div className="graph-controls">
      {settling && <small className="graph-pill muted">Layout …</small>}
      {truncated && <small className="graph-pill warn">Auf 5.000 Knoten begrenzt</small>}
      <button
        type="button"
        className={`graph-reload${loading || settling ? ' spinning' : ''}`}
        onClick={onReload}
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
  )
}

export function GraphCenterButton({ onCenter }: { onCenter: () => void }) {
  return (
    <button
      type="button"
      className="graph-center"
      onClick={onCenter}
      aria-label="Ansicht zentrieren"
      title="Ansicht zentrieren"
    >
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <circle cx="12" cy="12" r="3" />
        <path d="M12 2v4M12 18v4M2 12h4M18 12h4" />
      </svg>
    </button>
  )
}
