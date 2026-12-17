// Wiederverwendbare 3D-Graph-Szene (Spec §14, ADR 0012): WebGPURenderer (mit WebGL2-Fallback),
// InstancedMesh-Batching für Knoten/Wolken/Fäden, LineSegments für Kanten, Layout im Web Worker.
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import * as THREE from 'three'
import { WebGPURenderer } from 'three/webgpu'
import { OrbitControls } from 'three/addons/controls/OrbitControls.js'
import type { SettingsValues } from '../api.ts'
import { ActivityIcon, CheckIcon, CloseIcon, CopyIcon, CrosshairIcon, KeyboardIcon, RefreshIcon } from '../components/Icons.tsx'
import { embedded } from '../embed.ts'
import { useSettings } from '../settings.tsx'
import { useI18n } from '../i18n.tsx'
import type { LayoutRequest, LayoutUpdate } from './layout.worker.ts'
import {
  NebulaResources,
  TopicOverlay,
  createSphereImposterMaterial,
  edgeKey,
  geometries,
  nodeSize,
  puffStride,
  resolveShapeName,
  sphereQuadGeometry,
  type NebulaNode,
  type NodeStyle,
} from './nebula.ts'

export type SceneNode = NebulaNode & {
  label: string
  detail?: string | null
  expired?: boolean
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
  parent?: number | null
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
}

function linkColorForRelation(relation: string, linksCfg: SettingsValues['graph']['links']): string {
  switch (relation) {
    case 'links_to':
      return linksCfg.color_links_to
    case 'mentions':
      return linksCfg.color_mentions
    case 'similar':
      return linksCfg.color_similar
    case 'tagged':
      return linksCfg.color_tagged
    case 'about':
      return linksCfg.color_about
    default:
      return linksCfg.color_other
  }
}

function canvasBackground(values: SettingsValues): string {
  // Identisch mit ui.colors.background -> transparent lassen, damit der radiale CSS-Verlauf sichtbar bleibt.
  if (values.graph.colors.background.toLowerCase() === values.ui.colors.background.toLowerCase()) {
    return 'rgba(0,0,0,0)'
  }
  return values.graph.colors.background
}

interface NodeSlot {
  mesh: THREE.InstancedMesh
  instanceId: number
  scale: number
  billboard: boolean
}

/** Ab so vielen Knoten wird Antialiasing abgeschaltet (Füllrate, siehe docs/perf-graph.md). */
const AA_MAX_NODES = 2000
/** Ab so vielen Knoten (oder auf Touch-Geräten) wird die Pixeldichte auf 1,5 begrenzt. */
const LOW_RES_NODES = 3000

interface PerfSample {
  frameDeltaMs: number
  totalMs: number
  renderMs: number
  billboardsMs: number
  controlsMs: number
  raycastMs: number
  workerMs: number
}

interface PhaseStat {
  key: 'renderMs' | 'billboardsMs' | 'controlsMs' | 'raycastMs' | 'workerMs'
  label: string
  avgMs: number
  p95Ms: number
  maxMs: number
  pct: number
}

interface PerfSnapshot {
  backend: string
  nodes: number
  edges: number
  drawCalls: number
  triangles: number
  lines: number
  fps: number
  avgMs: number
  p95Ms: number
  maxMs: number
  recentTotals: number[]
  phases: PhaseStat[]
  recordedCount: number
}

function summarizeSamples(
  samples: readonly PerfSample[],
  meta: { backend: string; nodes: number; edges: number; drawCalls: number; triangles: number; lines: number },
  recentTotals: number[],
  recordedCount: number,
): PerfSnapshot {
  if (samples.length === 0) {
    return {
      ...meta,
      fps: 0,
      avgMs: 0,
      p95Ms: 0,
      maxMs: 0,
      recentTotals,
      phases: [
        { key: 'renderMs', label: 'Render', avgMs: 0, p95Ms: 0, maxMs: 0, pct: 0 },
        { key: 'billboardsMs', label: 'Billboards/Labels', avgMs: 0, p95Ms: 0, maxMs: 0, pct: 0 },
        { key: 'controlsMs', label: 'Controls/WASD', avgMs: 0, p95Ms: 0, maxMs: 0, pct: 0 },
        { key: 'raycastMs', label: 'Raycast/Hover', avgMs: 0, p95Ms: 0, maxMs: 0, pct: 0 },
        { key: 'workerMs', label: 'Layout Apply', avgMs: 0, p95Ms: 0, maxMs: 0, pct: 0 },
      ],
      recordedCount,
    }
  }
  const calc = (vals: number[]) => {
    const sorted = [...vals].sort((a, b) => a - b)
    const sum = vals.reduce((a, b) => a + b, 0)
    return {
      avg: sum / vals.length,
      p95: sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.95))],
      max: sorted[sorted.length - 1],
    }
  }
  const totals = calc(samples.map((s) => s.totalMs))
  const deltas = samples.map((s) => s.frameDeltaMs).filter((d) => d > 0 && d < 500)
  const avgDelta = deltas.length > 0 ? deltas.reduce((a, b) => a + b, 0) / deltas.length : 0
  const fps = avgDelta > 0 ? Math.round(1000 / avgDelta) : 0
  const totalAvg = Math.max(0.001, totals.avg)
  const defs: { key: PhaseStat['key']; label: string }[] = [
    { key: 'renderMs', label: 'Render' },
    { key: 'billboardsMs', label: 'Billboards/Labels' },
    { key: 'controlsMs', label: 'Controls/WASD' },
    { key: 'raycastMs', label: 'Raycast/Hover' },
    { key: 'workerMs', label: 'Layout Apply' },
  ]
  const phases: PhaseStat[] = defs.map(({ key, label }) => {
    const st = calc(samples.map((s) => s[key]))
    return {
      key,
      label,
      avgMs: st.avg,
      p95Ms: st.p95,
      maxMs: st.max,
      pct: Math.min(100, (st.avg / totalAvg) * 100),
    }
  })
  return {
    ...meta,
    fps,
    avgMs: totals.avg,
    p95Ms: totals.p95,
    maxMs: totals.max,
    recentTotals,
    phases,
    recordedCount,
  }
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
  layoutSeq = 0,
  root = null,
  wasdEnabled = false,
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
  layoutSeq?: number
  /** Root-Knoten, fest in der Mitte (ADR 0014). */
  root?: string | null
  wasdEnabled?: boolean
}) {
  const { t } = useI18n()
  const { values } = useSettings()
  const host = useRef<HTMLDivElement>(null)
  const overlay = useRef(new TopicOverlay())
  const resources = useRef(new NebulaResources())
  const styleRef = useRef(style)
  const highlightRef = useRef(highlight)
  const linkColorRef = useRef(linkColor)
  const valuesRef = useRef(values)
  const wasdEnabledRef = useRef(wasdEnabled)
  const setWasdModeRef = useRef((_enabled: boolean) => {})
  const refresh = useRef(() => {})
  const rerunLayout = useRef(() => {})

  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number } | null>(null)
  const [debugOpen, setDebugOpen] = useState(false)
  const [recording, setRecording] = useState(false)
  const [copied, setCopied] = useState(false)
  const [perfSnap, setPerfSnap] = useState<PerfSnapshot | null>(null)
  const debugOpenRef = useRef(false)
  const recordingRef = useRef(false)
  const recordSamplesRef = useRef<PerfSample[]>([])
  const liveSamplesRef = useRef<PerfSample[]>([])
  const perfMetaRef = useRef({
    backend: 'WebGPU',
    nodes: rawNodes.length,
    edges: edges.length,
    drawCalls: 0,
    triangles: 0,
    lines: 0,
  })
  const pushPerfUiRef = useRef(() => {})

  useEffect(() => {
    debugOpenRef.current = debugOpen
    if (debugOpen) pushPerfUiRef.current()
  }, [debugOpen])

  useEffect(() => {
    recordingRef.current = recording
    pushPerfUiRef.current()
  }, [recording])

  useEffect(() => {
    if (!ctxMenu) return
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setCtxMenu(null)
    }
    const onDown = (e: PointerEvent) => {
      if (!(e.target instanceof HTMLElement) || !e.target.closest('.graph-ctx-menu')) {
        setCtxMenu(null)
      }
    }
    window.addEventListener('keydown', onKey)
    window.addEventListener('pointerdown', onDown)
    return () => {
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('pointerdown', onDown)
    }
  }, [ctxMenu])

  useEffect(() => {
    wasdEnabledRef.current = wasdEnabled
    setWasdModeRef.current(wasdEnabled)
  }, [wasdEnabled])

  const visualKey = useMemo(
    () =>
      JSON.stringify([
        values.graph.nodes,
        values.graph.shapes,
        values.graph.links,
        values.graph.clouds,
        values.graph.labels,
        values.graph.colors,
        values.graph.physics.large_graph_nodes,
        values.code.shapes,
        values.ui.colors.background,
      ]),
    [values],
  )

  const physicsKey = useMemo(() => {
    const { large_graph_nodes: _large, ...layoutPhysics } = values.graph.physics
    const { root: _root, ...layoutTopics } = values.graph.topics
    return JSON.stringify([layoutPhysics, layoutTopics])
  }, [values.graph.physics, values.graph.topics])
  const lastLayoutTriggerRef = useRef(`${physicsKey}|${layoutSeq}`)

  useEffect(() => {
    valuesRef.current = values
    styleRef.current = style
    highlightRef.current = highlight
    linkColorRef.current = linkColor
    refresh.current()
  }, [values, style, highlight, linkColor, visualKey])

  useEffect(() => {
    valuesRef.current = values
    const nextTrigger = `${physicsKey}|${layoutSeq}`
    if (lastLayoutTriggerRef.current === nextTrigger) return
    lastLayoutTriggerRef.current = nextTrigger
    rerunLayout.current()
  }, [values, physicsKey, layoutSeq])

  useEffect(() => {
    const el = host.current!
    const vInit = valuesRef.current
    const nodes: PositionedNode<N>[] = rawNodes.map((n) => ({ ...n }))
    const indexById = new Map(nodes.map((n, i) => [n.id, i]))
    const byId = new Map(nodes.map((n) => [n.id, n]))
    const resolvedEdges = edges.flatMap((e) => {
      const si = indexById.get(e.src)
      const ti = indexById.get(e.dst)
      return si !== undefined && ti !== undefined ? [{ edge: e, si, ti }] : []
    })
    // `similar`-Kanten zwischen verschiedenen Wolken sind fast nie echte Bezüge
    // (die Ähnlichkeitswerte liegen dicht beieinander): sie bleiben für Layout und
    // Hervorhebung erhalten, werden im Ruhezustand aber nicht gezeichnet.
    const hideInIdle = resolvedEdges.map(({ edge, si, ti }) => {
      if (edge.relation !== 'similar') return false
      const ca = nodes[si].cluster
      const cb = nodes[ti].cluster
      return ca != null && cb != null && ca !== cb
    })

    const res = resources.current
    const fil = overlay.current
    const bigGraph = (v: SettingsValues) => nodes.length > v.graph.physics.large_graph_nodes
    const baseOpacity = (v: SettingsValues) => (bigGraph(v) ? v.graph.links.opacity_large : v.graph.links.opacity)
    const names = new Map(clusters.map((c) => [c.id, c.label]))
    const parents = new Map(clusters.map((c) => [c.id, c.parent ?? null]))

    const width0 = Math.max(1, el.clientWidth)
    const height0 = Math.max(1, el.clientHeight)

    const scene = new THREE.Scene()
    const camera = new THREE.PerspectiveCamera(60, width0 / height0, 0.5, 25000)
    camera.position.set(0, 0, 420)

    const ambientLight = new THREE.AmbientLight(0xffffff, 1.45)
    const dirLight = new THREE.DirectionalLight(0xffffff, 0.85)
    dirLight.position.set(120, 200, 160)
    scene.add(ambientLight, dirLight)

    // Render-Budget (docs/perf-graph.md): MSAA ist bei großen Graphen und hoher Pixeldichte der größte
    // Füllraten-Posten und fällt dort kaum auf; Handys und große Graphen bekommen eine kleinere Auflösung.
    const dpr = window.devicePixelRatio || 1
    const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches
    const renderer = new WebGPURenderer({ antialias: nodes.length <= AA_MAX_NODES && dpr < 2, alpha: true })
    renderer.info.autoReset = false
    renderer.setPixelRatio(Math.min(dpr, nodes.length > LOW_RES_NODES || coarse ? 1.5 : 2))
    renderer.setSize(width0, height0)
    renderer.domElement.style.display = 'block'
    renderer.domElement.style.width = '100%'
    renderer.domElement.style.height = '100%'
    el.appendChild(renderer.domElement)

    const applyBackground = (v: SettingsValues) => {
      const bg = canvasBackground(v)
      if (bg === 'rgba(0,0,0,0)') {
        renderer.setClearColor(0x000000, 0)
      } else {
        renderer.setClearColor(new THREE.Color(bg), 1)
      }
    }
    applyBackground(vInit)

    const controls = new OrbitControls(camera, renderer.domElement)
    controls.enableDamping = true
    controls.dampingFactor = 0.08
    controls.minDistance = 8
    controls.maxDistance = 14000

    // Hover-Tooltip DOM-Element (ohne innerHTML, XSS-sicher)
    const tipEl = document.createElement('div')
    tipEl.className = 'graph-hover-tip'
    tipEl.hidden = true
    const tipTitle = document.createElement('strong')
    const tipDetail = document.createElement('small')
    tipDetail.className = 'muted'
    tipEl.append(tipTitle, tipDetail)
    el.appendChild(tipEl)

    // Knoten-Batch-Gruppe + Edge-Batch-Geometrien
    const nodeGroup = new THREE.Group()
    scene.add(nodeGroup)
    scene.add(fil.group)

    let nodeMeshes: THREE.InstancedMesh[] = []
    let nodeMaterials: THREE.Material[] = []
    let nodeSlots: NodeSlot[] = []
    let billboardSlots: { nodeIdx: number; slot: NodeSlot }[] = []
    let currentStyles: NodeStyle[] = []

    const edgeCount = resolvedEdges.length
    const basePos = new Float32Array(edgeCount * 6)
    const baseCol = new Float32Array(edgeCount * 6)
    const basePosAttr = new THREE.BufferAttribute(basePos, 3)
    const baseColAttr = new THREE.BufferAttribute(baseCol, 3)
    const baseGeom = new THREE.BufferGeometry()
    baseGeom.setAttribute('position', basePosAttr)
    baseGeom.setAttribute('color', baseColAttr)
    const baseMat = new THREE.LineBasicMaterial({
      vertexColors: true,
      transparent: true,
      opacity: baseOpacity(vInit),
      depthWrite: false,
    })
    const baseLines = new THREE.LineSegments(baseGeom, baseMat)
    baseLines.frustumCulled = false
    baseLines.renderOrder = -2
    scene.add(baseLines)

    const hlPos = new Float32Array(edgeCount * 6)
    const hlPosAttr = new THREE.BufferAttribute(hlPos, 3)
    const hlGeom = new THREE.BufferGeometry()
    hlGeom.setAttribute('position', hlPosAttr)
    hlGeom.setDrawRange(0, 0)
    const hlMat = new THREE.LineBasicMaterial({
      color: vInit.graph.links.highlight_color,
      transparent: true,
      opacity: vInit.graph.links.highlight_opacity,
      depthWrite: false,
    })
    const hlLines = new THREE.LineSegments(hlGeom, hlMat)
    hlLines.frustumCulled = false
    hlLines.visible = false
    hlLines.renderOrder = -1
    scene.add(hlLines)

    const _mat4 = new THREE.Matrix4()
    const _pos3 = new THREE.Vector3()
    const _scale3 = new THREE.Vector3()
    const _quat = new THREE.Quaternion()
    const _tmpColor = new THREE.Color()

    const isActiveLink = (e: E) => {
      const h = highlightRef.current
      if (!h) return true
      return h.edges.has(edgeKey(e.src, e.dst, e.relation))
    }

    const baseColorHex = (e: E) =>
      linkColorRef.current ? linkColorRef.current(e) : linkColorForRelation(e.relation, valuesRef.current.graph.links)

    const clearNodeBatches = () => {
      for (const m of nodeMaterials) m.dispose()
      nodeGroup.clear()
      nodeMeshes = []
      nodeMaterials = []
      nodeSlots = []
      billboardSlots = []
    }

    const syncNodeMatrices = () => {
      for (let i = 0; i < nodes.length; i++) {
        const slot = nodeSlots[i]
        if (!slot) continue
        const n = nodes[i]
        if (n.x == null) {
          _pos3.set(0, 0, 0)
          _scale3.set(0, 0, 0)
        } else {
          _pos3.set(n.x, n.y ?? 0, n.z ?? 0)
          _scale3.set(slot.scale, slot.scale, slot.scale)
        }
        _mat4.compose(_pos3, slot.billboard ? camera.quaternion : _quat, _scale3)
        slot.mesh.setMatrixAt(slot.instanceId, _mat4)
      }
      for (const mesh of nodeMeshes) {
        mesh.instanceMatrix.needsUpdate = true
      }
    }

    const syncSphereBillboards = () => {
      if (billboardSlots.length === 0) return
      const seen = new Set<THREE.InstancedMesh>()
      for (const { nodeIdx, slot } of billboardSlots) {
        const n = nodes[nodeIdx]
        if (n.x == null) continue
        _pos3.set(n.x, n.y ?? 0, n.z ?? 0)
        _scale3.set(slot.scale, slot.scale, slot.scale)
        _mat4.compose(_pos3, camera.quaternion, _scale3)
        slot.mesh.setMatrixAt(slot.instanceId, _mat4)
        seen.add(slot.mesh)
      }
      for (const mesh of seen) {
        mesh.instanceMatrix.needsUpdate = true
      }
    }

    const rebuildNodeBatches = (v: SettingsValues) => {
      clearNodeBatches()
      if (nodes.length === 0) return

      const stride = puffStride(nodes, v.graph.clouds)
      currentStyles = new Array(nodes.length)
      const buckets = new Map<string, { shape: keyof typeof geometries; style: NodeStyle; indices: number[] }>()

      for (let i = 0; i < nodes.length; i++) {
        const n = nodes[i]
        const s = styleRef.current(n, stride)
        currentStyles[i] = s
        const shape = resolveShapeName(n.kind, v)
        const bucket = s.selected ? 'selected' : s.bright ? 'highlight' : s.dim ? 'dim' : 'normal'
        const key = `${shape}|${bucket}|${s.color}|${s.opacity}|${s.emissiveIntensity}`
        let entry = buckets.get(key)
        if (!entry) {
          entry = { shape, style: s, indices: [] }
          buckets.set(key, entry)
        }
        entry.indices.push(i)
      }

      nodeSlots = new Array(nodes.length)
      for (const entry of buckets.values()) {
        const isSphere = entry.shape === 'sphere'
        const mat: THREE.Material = isSphere
          ? createSphereImposterMaterial(entry.style.color, entry.style.opacity, entry.style.emissiveIntensity)
          : new THREE.MeshLambertMaterial({
              color: entry.style.color,
              emissive: entry.style.color,
              emissiveIntensity: entry.style.emissiveIntensity,
              transparent: entry.style.opacity < 0.99,
              opacity: entry.style.opacity,
            })
        const geom = isSphere ? sphereQuadGeometry : geometries[entry.shape]
        const mesh = new THREE.InstancedMesh(geom, mat, entry.indices.length)
        mesh.frustumCulled = false
        mesh.userData.nodeIndices = entry.indices
        for (let instanceId = 0; instanceId < entry.indices.length; instanceId++) {
          const nodeIdx = entry.indices[instanceId]
          const n = nodes[nodeIdx]
          const slot: NodeSlot = {
            mesh,
            instanceId,
            scale: nodeSize(n.degree, v.graph.nodes) * entry.style.scale,
            billboard: isSphere,
          }
          nodeSlots[nodeIdx] = slot
          if (isSphere) billboardSlots.push({ nodeIdx, slot })
        }
        nodeGroup.add(mesh)
        nodeMeshes.push(mesh)
        nodeMaterials.push(mat)
      }

      syncNodeMatrices()
    }

    const syncEdgePositions = () => {
      for (let i = 0; i < edgeCount; i++) {
        const { si, ti } = resolvedEdges[i]
        const a = nodes[si]
        const b = hideInIdle[i] ? a : nodes[ti]
        const off = i * 6
        basePos[off] = a.x ?? 0
        basePos[off + 1] = a.y ?? 0
        basePos[off + 2] = a.z ?? 0
        basePos[off + 3] = b.x ?? 0
        basePos[off + 4] = b.y ?? 0
        basePos[off + 5] = b.z ?? 0
      }
      basePosAttr.needsUpdate = true

      if (highlightRef.current) {
        let count = 0
        for (let i = 0; i < edgeCount; i++) {
          const { edge, si, ti } = resolvedEdges[i]
          if (!isActiveLink(edge)) continue
          const a = nodes[si]
          const b = nodes[ti]
          const off = count * 6
          hlPos[off] = a.x ?? 0
          hlPos[off + 1] = a.y ?? 0
          hlPos[off + 2] = a.z ?? 0
          hlPos[off + 3] = b.x ?? 0
          hlPos[off + 4] = b.y ?? 0
          hlPos[off + 5] = b.z ?? 0
          count++
        }
        hlGeom.setDrawRange(0, count * 2)
        hlPosAttr.needsUpdate = true
      }
    }

    const syncEdgeVisuals = (v: SettingsValues, h: Highlight | null) => {
      if (!h) {
        baseLines.visible = true
        hlLines.visible = false
        baseMat.opacity = baseOpacity(v)
        baseMat.needsUpdate = true
        for (let i = 0; i < edgeCount; i++) {
          _tmpColor.set(baseColorHex(resolvedEdges[i].edge))
          const off = i * 6
          baseCol[off] = _tmpColor.r
          baseCol[off + 1] = _tmpColor.g
          baseCol[off + 2] = _tmpColor.b
          baseCol[off + 3] = _tmpColor.r
          baseCol[off + 4] = _tmpColor.g
          baseCol[off + 5] = _tmpColor.b
        }
        baseColAttr.needsUpdate = true
      } else {
        baseLines.visible = false
        hlLines.visible = true
        hlMat.color.set(v.graph.links.highlight_color)
        hlMat.opacity = v.graph.links.highlight_opacity
        hlMat.needsUpdate = true
        syncEdgePositions()
      }
    }

    const updateLabels = () => {
      syncSphereBillboards()
      fil.updateLabels(camera, el.clientHeight, highlightRef.current !== null, valuesRef.current.graph.labels)
    }

    const updateOverlay = () => {
      res.beginPass()
      fil.update(
        nodes,
        edges,
        highlightRef.current?.nodes ?? null,
        currentStyles,
        names,
        valuesRef.current,
        res,
        parents,
      )
      res.endPass()
      updateLabels()
    }

    // Unified render-on-demand loop + profiler instrumentation (idle GPU/CPU = 0 when settled)
    let ready = false
    let disposed = false
    let dirty = true
    let controlsDirty = false
    let isOrbitDragging = false
    let rafId = 0
    let inTick = false
    let accRaycastMs = 0
    let accWorkerMs = 0
    let lastRenderTimestamp = 0
    let lastUiPush = 0
    let renderCount = 0
    let camAnim: {
      fromPos: THREE.Vector3
      toPos: THREE.Vector3
      fromTarget: THREE.Vector3
      toTarget: THREE.Vector3
      start: number
      duration: number
    } | null = null

    liveSamplesRef.current = []
    perfMetaRef.current = {
      backend: 'WebGPU',
      nodes: nodes.length,
      edges: edgeCount,
      drawCalls: 0,
      triangles: 0,
      lines: 0,
    }

    pushPerfUiRef.current = () => {
      const recent = liveSamplesRef.current.map((s) => s.totalMs)
      const active =
        recordingRef.current || recordSamplesRef.current.length > 0
          ? recordSamplesRef.current
          : liveSamplesRef.current
      setPerfSnap(summarizeSamples(active, perfMetaRef.current, recent, recordSamplesRef.current.length))
    }

    const moveKeys = new Set([
      'KeyW',
      'KeyS',
      'KeyA',
      'KeyD',
      'KeyQ',
      'KeyE',
      'Space',
      'ArrowUp',
      'ArrowDown',
      'ArrowLeft',
      'ArrowRight',
    ])
    const pressed = new Set<string>()
    let lastFlyTime = 0
    const fwdVec = new THREE.Vector3()
    const rightVec = new THREE.Vector3()
    const upVec = new THREE.Vector3()
    const deltaVec = new THREE.Vector3()
    const lookEuler = new THREE.Euler(0, 0, 0, 'YXZ')

    const syncLookFromCamera = () => {
      lookEuler.setFromQuaternion(camera.quaternion, 'YXZ')
    }

    const hasActiveMoveKey = () =>
      wasdEnabledRef.current &&
      (pressed.has('KeyW') ||
        pressed.has('KeyS') ||
        pressed.has('KeyA') ||
        pressed.has('KeyD') ||
        pressed.has('KeyQ') ||
        pressed.has('KeyE') ||
        pressed.has('Space') ||
        pressed.has('ArrowUp') ||
        pressed.has('ArrowDown') ||
        pressed.has('ArrowLeft') ||
        pressed.has('ArrowRight'))

    const tick = (now: number) => {
      rafId = 0
      if (disposed) return

      inTick = true
      let moved = false
      let keepLoop = false
      try {
        const tFrame0 = performance.now()

        const tCtrl0 = performance.now()
        if (camAnim) {
          const t = camAnim.duration <= 0 ? 1 : Math.min(1, (now - camAnim.start) / camAnim.duration)
          const ease = 1 - Math.pow(1 - t, 3)
          camera.position.lerpVectors(camAnim.fromPos, camAnim.toPos, ease)
          controls.target.lerpVectors(camAnim.fromTarget, camAnim.toTarget, ease)
          moved = true
          if (t >= 1) {
            camAnim = null
            syncLookFromCamera()
          } else {
            keepLoop = true
          }
        }

        if (hasActiveMoveKey()) {
          const fwdAxis =
            (pressed.has('KeyW') || pressed.has('ArrowUp') ? 1 : 0) -
            (pressed.has('KeyS') || pressed.has('ArrowDown') ? 1 : 0)
          const rightAxis =
            (pressed.has('KeyD') || pressed.has('ArrowRight') ? 1 : 0) -
            (pressed.has('KeyA') || pressed.has('ArrowLeft') ? 1 : 0)
          const upAxis =
            (pressed.has('KeyE') || pressed.has('Space') ? 1 : 0) - (pressed.has('KeyQ') ? 1 : 0)

          if (fwdAxis !== 0 || rightAxis !== 0 || upAxis !== 0) {
            const dt = Math.min(0.05, Math.max(0.001, (now - lastFlyTime) / 1000))
            lastFlyTime = now

            camera.getWorldDirection(fwdVec)
            upVec.copy(camera.up).normalize()
            rightVec.crossVectors(fwdVec, upVec)
            if (rightVec.lengthSq() > 1e-6) rightVec.normalize()

            const dist = camera.position.distanceTo(controls.target)
            const boost = pressed.has('ShiftLeft') || pressed.has('ShiftRight') ? 2.8 : 1.0
            const speed = Math.max(40, dist * 0.85) * boost

            deltaVec
              .set(0, 0, 0)
              .addScaledVector(fwdVec, fwdAxis)
              .addScaledVector(rightVec, rightAxis)
              .addScaledVector(upVec, upAxis)
            if (deltaVec.lengthSq() > 1e-6) {
              deltaVec.normalize().multiplyScalar(speed * dt)
              camera.position.add(deltaVec)
              controls.target.add(deltaVec)
              moved = true
            }
            keepLoop = true
          }
        }

        if (controls.enabled) {
          if (controls.update()) moved = true
          if (isOrbitDragging || moved) keepLoop = true
        }
        const controlsMs = performance.now() - tCtrl0

        let billboardsMs = 0
        if (moved || controlsDirty) {
          const tBb0 = performance.now()
          updateLabels()
          billboardsMs = performance.now() - tBb0
          controlsDirty = false
        }

        if (ready && (dirty || moved)) {
          const tRender0 = performance.now()
          renderer.info.reset()
          renderer.render(scene, camera)
          renderCount++
          const renderMs = performance.now() - tRender0
          dirty = false

          const rInfo = renderer.info.render as { drawCalls?: number; calls: number; triangles: number; lines: number }
          perfMetaRef.current.drawCalls = rInfo.drawCalls ?? rInfo.calls
          perfMetaRef.current.triangles = rInfo.triangles
          perfMetaRef.current.lines = rInfo.lines

          const frameDeltaMs = lastRenderTimestamp > 0 ? now - lastRenderTimestamp : 0
          lastRenderTimestamp = now
          const raycastMs = accRaycastMs
          const workerMs = accWorkerMs
          accRaycastMs = 0
          accWorkerMs = 0
          const totalMs = performance.now() - tFrame0 + raycastMs + workerMs
          const sample: PerfSample = {
            frameDeltaMs,
            totalMs,
            renderMs,
            billboardsMs,
            controlsMs,
            raycastMs,
            workerMs,
          }

          const live = liveSamplesRef.current
          live.push(sample)
          if (live.length > 60) live.shift()

          if (recordingRef.current) {
            recordSamplesRef.current.push(sample)
            if (recordSamplesRef.current.length >= 600) {
              recordingRef.current = false
              setRecording(false)
            }
          }

          if ((debugOpenRef.current || recordingRef.current) && now - lastUiPush >= 120) {
            lastUiPush = now
            pushPerfUiRef.current()
          }
        }
      } finally {
        inTick = false
      }

      if ((keepLoop || dirty) && !rafId && !disposed) {
        rafId = requestAnimationFrame(tick)
      }
    }

    const requestRender = () => {
      dirty = true
      if (!inTick && !rafId && !disposed) {
        rafId = requestAnimationFrame(tick)
      }
    }

    const animateCamera = (toPos: THREE.Vector3, toTarget: THREE.Vector3, durationMs: number) => {
      if (durationMs <= 0) {
        camAnim = null
        camera.position.copy(toPos)
        controls.target.copy(toTarget)
        controls.update()
        syncLookFromCamera()
        updateLabels()
        requestRender()
        return
      }
      camAnim = {
        fromPos: camera.position.clone(),
        toPos: toPos.clone(),
        fromTarget: controls.target.clone(),
        toTarget: toTarget.clone(),
        start: performance.now(),
        duration: durationMs,
      }
      requestRender()
    }

    const zoomToFit = (durationMs: number, padding = 60) => {
      let minX = Infinity
      let minY = Infinity
      let minZ = Infinity
      let maxX = -Infinity
      let maxY = -Infinity
      let maxZ = -Infinity
      let count = 0
      for (const n of nodes) {
        if (n.x == null) continue
        const x = n.x
        const y = n.y ?? 0
        const z = n.z ?? 0
        if (x < minX) minX = x
        if (y < minY) minY = y
        if (z < minZ) minZ = z
        if (x > maxX) maxX = x
        if (y > maxY) maxY = y
        if (z > maxZ) maxZ = z
        count++
      }
      if (count === 0) return

      const center = new THREE.Vector3((minX + maxX) / 2, (minY + maxY) / 2, (minZ + maxZ) / 2)
      let maxR = 10
      for (const n of nodes) {
        if (n.x == null) continue
        const d = center.distanceTo(_pos3.set(n.x, n.y ?? 0, n.z ?? 0))
        if (d > maxR) maxR = d
      }

      const fovRad = THREE.MathUtils.degToRad(camera.fov)
      const dist = Math.max(80, (maxR / Math.tan(fovRad / 2)) * 1.15 + padding)
      const dir = camera.position.clone().sub(controls.target)
      if (dir.lengthSq() < 1e-6) dir.set(0, 0.2, 1)
      dir.normalize()

      animateCamera(center.clone().addScaledVector(dir, dist), center, durationMs)
    }

    let settlingNow = true
    let pendingFocusId: string | null = null
    let activeWorker: Worker | null = null

    const flyToNode = (n: PositionedNode<N>) => {
      const inter = valuesRef.current.graph.interaction
      const nx = n.x ?? 0
      const ny = n.y ?? 0
      const nz = n.z ?? 0
      const dx = camera.position.x - nx
      const dy = camera.position.y - ny
      const dz = camera.position.z - nz
      const cur = Math.hypot(dx, dy, dz) || 1
      const minD = inter.focus_distance_min
      const maxD = Math.max(minD, inter.focus_distance_max)
      const dist = cur <= minD ? cur : Math.max(minD, Math.min(maxD, cur * 0.65))
      const s = dist / cur
      let shiftX = 0
      let shiftY = 0
      let shiftZ = 0
      if (window.innerWidth < 700) {
        // Auf schmalen Viewports Platz für das Bottom-Sheet (~28–60 vh) lassen: Knoten ins obere Drittel setzen.
        const fwd = new THREE.Vector3(-dx / cur, -dy / cur, -dz / cur)
        const right = new THREE.Vector3().crossVectors(fwd, camera.up)
        if (right.lengthSq() < 1e-6) right.set(1, 0, 0)
        else right.normalize()
        const camUp = new THREE.Vector3().crossVectors(right, fwd).normalize()
        const halfH = dist * Math.tan(THREE.MathUtils.degToRad(camera.fov) / 2)
        const offset = -0.32 * halfH
        shiftX = camUp.x * offset
        shiftY = camUp.y * offset
        shiftZ = camUp.z * offset
      }
      animateCamera(
        new THREE.Vector3(nx + dx * s + shiftX, ny + dy * s + shiftY, nz + dz * s + shiftZ),
        new THREE.Vector3(nx + shiftX, ny + shiftY, nz + shiftZ),
        inter.focus_ms,
      )
    }

    centerRef.current = () => {
      pendingFocusId = null
      zoomToFit(valuesRef.current.graph.interaction.fit_ms, 60)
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
      __perf?: () => { renders: number; samples: PerfSample[]; meta: typeof perfMetaRef.current }
    }
    // Test-/Messhaken (Playwright, docs/perf-graph.md): Render-Zähler und letzte Profiler-Samples.
    canvasHost.__perf = () => ({
      renders: renderCount,
      samples: [...liveSamplesRef.current],
      meta: { ...perfMetaRef.current },
    })
    canvasHost.__nodeScreenPos = (id: string) => {
      const node = byId.get(id)
      if (!node) return null
      camera.updateMatrixWorld()
      const world = new THREE.Vector3(node.x ?? 0, node.y ?? 0, node.z ?? 0)
      const v = world.project(camera)
      const rect = el.getBoundingClientRect()
      return {
        x: rect.left + ((v.x + 1) / 2) * rect.width,
        y: rect.top + ((-v.y + 1) / 2) * rect.height,
      }
    }

    const onControlsStart = () => {
      camAnim = null
      isOrbitDragging = true
      requestRender()
    }
    const onControlsChange = () => {
      controlsDirty = true
      requestRender()
    }
    const onControlsEnd = () => {
      isOrbitDragging = false
    }
    controls.addEventListener('start', onControlsStart)
    controls.addEventListener('change', onControlsChange)
    controls.addEventListener('end', onControlsEnd)

    const stopFly = () => {
      pressed.clear()
    }

    const applyMouseLook = (dx: number, dy: number) => {
      if (!wasdEnabledRef.current || (dx === 0 && dy === 0)) return
      camAnim = null
      const sensitivity = 0.0024
      lookEuler.y -= dx * sensitivity
      lookEuler.x = Math.max(-Math.PI / 2 + 0.05, Math.min(Math.PI / 2 - 0.05, lookEuler.x - dy * sensitivity))
      camera.quaternion.setFromEuler(lookEuler)
      const dist = Math.max(40, camera.position.distanceTo(controls.target))
      camera.getWorldDirection(fwdVec)
      controls.target.copy(camera.position).addScaledVector(fwdVec, dist)
      updateLabels()
      requestRender()
    }

    setWasdModeRef.current = (enabled: boolean) => {
      if (enabled) {
        controls.enabled = false
        syncLookFromCamera()
        renderer.domElement.style.cursor = 'crosshair'
      } else {
        stopFly()
        if (document.pointerLockElement === renderer.domElement) {
          document.exitPointerLock?.()
        }
        controls.enabled = true
        controls.update()
        renderer.domElement.style.cursor = 'grab'
      }
    }
    setWasdModeRef.current(wasdEnabledRef.current)

    const isEditableTarget = (target: EventTarget | null) => {
      if (!(target instanceof HTMLElement)) return false
      if (target.isContentEditable) return true
      const tag = target.tagName
      return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT'
    }

    const onKeyDown = (e: KeyboardEvent) => {
      if (!wasdEnabledRef.current || e.ctrlKey || e.metaKey || e.altKey || isEditableTarget(e.target)) return
      if (e.code === 'ShiftLeft' || e.code === 'ShiftRight') {
        pressed.add(e.code)
        return
      }
      if (!moveKeys.has(e.code)) return
      if (e.code === 'Space' || e.code.startsWith('Arrow')) e.preventDefault()
      camAnim = null
      pressed.add(e.code)
      lastFlyTime = performance.now()
      requestRender()
    }

    const onKeyUp = (e: KeyboardEvent) => {
      pressed.delete(e.code)
    }

    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('keyup', onKeyUp)
    window.addEventListener('blur', stopFly)

    // Raycasting (rAF-coalesced) + First-Person Mouse-Look + Right-Click Context Menu
    const raycaster = new THREE.Raycaster()
    const pointerNdc = new THREE.Vector2()
    let downPos: { x: number; y: number } | null = null
    let rightDownPos: { x: number; y: number } | null = null
    let prevDragPos: { x: number; y: number } | null = null
    let pendingHover: { x: number; y: number } | null = null
    let hoverRaf = 0

    const pickNode = (clientX: number, clientY: number): PositionedNode<N> | null => {
      if (nodes.length === 0 || nodeSlots.length === 0) return null
      const t0 = performance.now()
      const rect = renderer.domElement.getBoundingClientRect()
      if (rect.width <= 0 || rect.height <= 0) return null
      pointerNdc.x = ((clientX - rect.left) / rect.width) * 2 - 1
      pointerNdc.y = -((clientY - rect.top) / rect.height) * 2 + 1
      raycaster.setFromCamera(pointerNdc, camera)
      const { origin, direction } = raycaster.ray
      const ox = origin.x
      const oy = origin.y
      const oz = origin.z
      const dx = direction.x
      const dy = direction.y
      const dz = direction.z

      let bestIdx = -1
      let bestDist = Infinity
      for (let i = 0; i < nodes.length; i++) {
        const slot = nodeSlots[i]
        if (!slot) continue
        const n = nodes[i]
        if (n.x == null) continue
        const r = slot.scale * 1.25
        const r2 = r * r
        const cx = n.x - ox
        const cy = (n.y ?? 0) - oy
        const cz = (n.z ?? 0) - oz
        const proj = cx * dx + cy * dy + cz * dz
        const dist2 = cx * cx + cy * cy + cz * cz
        if (proj < 0 && dist2 > r2) continue
        const d2 = dist2 - proj * proj
        if (d2 > r2) continue
        const thc = Math.sqrt(r2 - d2)
        const hitDist = proj - thc >= 0 ? proj - thc : proj + thc
        if (hitDist >= 0 && hitDist < bestDist) {
          bestDist = hitDist
          bestIdx = i
        }
      }
      accRaycastMs += performance.now() - t0
      return bestIdx >= 0 ? nodes[bestIdx] : null
    }

    const defaultCursor = () => (wasdEnabledRef.current ? 'crosshair' : 'grab')

    const hideTip = () => {
      pendingHover = null
      if (hoverRaf) {
        cancelAnimationFrame(hoverRaf)
        hoverRaf = 0
      }
      tipEl.hidden = true
      renderer.domElement.style.cursor = defaultCursor()
    }

    const flushHover = () => {
      hoverRaf = 0
      const pos = pendingHover
      pendingHover = null
      if (!pos || disposed) return
      const hit = pickNode(pos.x, pos.y)
      if (!hit) {
        tipEl.hidden = true
        renderer.domElement.style.cursor = defaultCursor()
        return
      }
      renderer.domElement.style.cursor = 'pointer'
      tipTitle.textContent = hit.label.length > 60 ? `${hit.label.slice(0, 59).trimEnd()}…` : hit.label
      tipDetail.textContent = hit.detail ?? ''
      tipDetail.hidden = !hit.detail
      const rect = el.getBoundingClientRect()
      tipEl.style.left = `${Math.min(rect.width - 180, Math.max(8, pos.x - rect.left + 12))}px`
      tipEl.style.top = `${Math.min(rect.height - 48, Math.max(8, pos.y - rect.top + 12))}px`
      tipEl.hidden = false
    }

    const onDocumentMouseMove = (e: MouseEvent) => {
      if (!wasdEnabledRef.current || document.pointerLockElement !== renderer.domElement) return
      tipEl.hidden = true
      applyMouseLook(e.movementX, e.movementY)
    }

    const onPointerMove = (e: PointerEvent) => {
      if (wasdEnabledRef.current && document.pointerLockElement === renderer.domElement) return
      if (e.buttons !== 0) {
        setCtxMenu(null)
        tipEl.hidden = true
        if (wasdEnabledRef.current && (e.buttons & 1 || e.buttons & 2)) {
          const dx = e.movementX || (prevDragPos ? e.clientX - prevDragPos.x : 0)
          const dy = e.movementY || (prevDragPos ? e.clientY - prevDragPos.y : 0)
          prevDragPos = { x: e.clientX, y: e.clientY }
          applyMouseLook(dx, dy)
        }
        return
      }
      prevDragPos = null
      pendingHover = { x: e.clientX, y: e.clientY }
      if (!hoverRaf) {
        hoverRaf = requestAnimationFrame(flushHover)
      }
    }

    const onPointerDown = (e: PointerEvent) => {
      setCtxMenu(null)
      if (e.button === 0) downPos = { x: e.clientX, y: e.clientY }
      if (e.button === 2) rightDownPos = { x: e.clientX, y: e.clientY }
      if (wasdEnabledRef.current && (e.button === 0 || e.button === 2)) {
        prevDragPos = { x: e.clientX, y: e.clientY }
      }
    }

    const onPointerUp = (e: PointerEvent) => {
      prevDragPos = null
      if (e.button !== 0 || !downPos) return
      const movedDist = Math.hypot(e.clientX - downPos.x, e.clientY - downPos.y)
      downPos = null
      if (movedDist > 5) return
      const hit = pickNode(e.clientX, e.clientY)
      pendingFocusId = null
      if (hit) {
        onSelect(hit)
        flyToNode(hit)
      } else {
        onSelect(null)
        if (wasdEnabledRef.current && document.pointerLockElement !== renderer.domElement) {
          void Promise.resolve(renderer.domElement.requestPointerLock?.()).catch(() => undefined)
        }
      }
    }

    const onWheel = (e: WheelEvent) => {
      if (!wasdEnabledRef.current) return
      e.preventDefault()
      camAnim = null
      camera.getWorldDirection(fwdVec)
      const dist = Math.max(40, camera.position.distanceTo(controls.target))
      const step = -Math.sign(e.deltaY) * Math.max(12, dist * 0.12)
      camera.position.addScaledVector(fwdVec, step)
      controls.target.addScaledVector(fwdVec, step)
      controlsDirty = true
      requestRender()
    }

    const onContextMenu = (e: MouseEvent) => {
      e.preventDefault()
      const movedDist = rightDownPos ? Math.hypot(e.clientX - rightDownPos.x, e.clientY - rightDownPos.y) : 0
      rightDownPos = null
      if (movedDist > 5) return
      if (document.pointerLockElement === renderer.domElement) {
        document.exitPointerLock?.()
      }
      const rect = el.getBoundingClientRect()
      setCtxMenu({
        x: Math.min(Math.max(8, rect.width - 200), Math.max(8, e.clientX - rect.left)),
        y: Math.min(Math.max(8, rect.height - 84), Math.max(8, e.clientY - rect.top)),
      })
    }

    renderer.domElement.style.cursor = defaultCursor()
    document.addEventListener('mousemove', onDocumentMouseMove)
    renderer.domElement.addEventListener('pointermove', onPointerMove)
    renderer.domElement.addEventListener('pointerleave', hideTip)
    renderer.domElement.addEventListener('pointerdown', onPointerDown)
    renderer.domElement.addEventListener('pointerup', onPointerUp)
    renderer.domElement.addEventListener('wheel', onWheel, { passive: false })
    renderer.domElement.addEventListener('contextmenu', onContextMenu)

    refresh.current = () => {
      const v = valuesRef.current
      const h = highlightRef.current
      applyBackground(v)
      rebuildNodeBatches(v)
      syncEdgeVisuals(v, h)
      updateOverlay()
      requestRender()
    }

    // Initiales Batch-Setup vor dem ersten Worker-Frame
    rebuildNodeBatches(vInit)
    syncEdgePositions()
    syncEdgeVisuals(vInit, highlightRef.current)

    const startWorker = (preservePositions: boolean) => {
      activeWorker?.terminate()
      const worker = new Worker(new URL('./layout.worker.ts', import.meta.url), { type: 'module' })
      activeWorker = worker
      let fitted = preservePositions
      settlingNow = true
      onSettling(true)

      worker.onmessage = (e: MessageEvent<LayoutUpdate>) => {
        if (activeWorker !== worker || disposed) return
        const tW0 = performance.now()
        const p = e.data.positions
        nodes.forEach((n, i) => {
          n.x = p[i * 3]
          n.y = p[i * 3 + 1]
          n.z = p[i * 3 + 2]
        })
        syncNodeMatrices()
        syncEdgePositions()
        updateOverlay()
        accWorkerMs += performance.now() - tW0
        requestRender()

        const wasFitted = fitted
        if (!preservePositions && (!fitted || e.data.done)) {
          const ms = fitted ? valuesRef.current.graph.interaction.fit_ms : 0
          if (!pendingFocusId) {
            setTimeout(() => {
              if (!pendingFocusId && activeWorker === worker && !disposed) zoomToFit(ms, 60)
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

      const v = valuesRef.current
      worker.postMessage({
        nodes: nodes.map((n) => ({
          id: n.id,
          degree: n.degree,
          kind: n.kind,
          cluster: n.cluster,
          sub: n.topic_path?.length ? n.topic_path[n.topic_path.length - 1] : n.cluster,
          path: n.topic_path,
          ...(preservePositions && n.x != null ? { x: n.x, y: n.y, z: n.z } : {}),
        })),
        center: clusters.find((c) => c.center)?.id ?? null,
        root,
        links: edges.map((e) => ({ source: e.src, target: e.dst, weight: e.weight })),
        physics: v.graph.physics,
        topics: v.graph.topics,
      } satisfies LayoutRequest)
    }

    rerunLayout.current = () => startWorker(true)
    startWorker(false)

    void renderer
      .init()
      .then(() => {
        if (disposed) {
          void renderer.dispose()
          return
        }
        const isWebGpu = Boolean((renderer.backend as { isWebGPUBackend?: boolean })?.isWebGPUBackend)
        perfMetaRef.current.backend = isWebGpu ? 'WebGPU' : 'WebGL2'
        ready = true
        requestRender()
      })
      .catch((err) => {
        console.warn('WebGPU/WebGL renderer init failed:', err)
      })

    const resize = new ResizeObserver(() => {
      const w = Math.max(1, el.clientWidth)
      const h = Math.max(1, el.clientHeight)
      camera.aspect = w / h
      camera.updateProjectionMatrix()
      renderer.setSize(w, h)
      updateLabels()
      requestRender()
    })
    resize.observe(el)

    return () => {
      disposed = true
      if (rafId) cancelAnimationFrame(rafId)
      if (hoverRaf) cancelAnimationFrame(hoverRaf)
      pushPerfUiRef.current = () => {}
      window.removeEventListener('keydown', onKeyDown)
      window.removeEventListener('keyup', onKeyUp)
      window.removeEventListener('blur', stopFly)
      stopFly()
      setWasdModeRef.current = () => {}
      if (document.pointerLockElement === renderer.domElement) {
        document.exitPointerLock?.()
      }
      controls.removeEventListener('start', onControlsStart)
      controls.removeEventListener('change', onControlsChange)
      controls.removeEventListener('end', onControlsEnd)
      controls.dispose()
      document.removeEventListener('mousemove', onDocumentMouseMove)
      renderer.domElement.removeEventListener('pointermove', onPointerMove)
      renderer.domElement.removeEventListener('pointerleave', hideTip)
      renderer.domElement.removeEventListener('pointerdown', onPointerDown)
      renderer.domElement.removeEventListener('pointerup', onPointerUp)
      renderer.domElement.removeEventListener('wheel', onWheel)
      renderer.domElement.removeEventListener('contextmenu', onContextMenu)
      activeWorker?.terminate()
      activeWorker = null
      resize.disconnect()
      delete canvasHost.__nodeScreenPos
      delete canvasHost.__perf
      centerRef.current = () => {}
      if (focusRef) focusRef.current = () => {}
      refresh.current = () => {}
      rerunLayout.current = () => {}
      clearNodeBatches()
      baseGeom.dispose()
      baseMat.dispose()
      hlGeom.dispose()
      hlMat.dispose()
      scene.remove(fil.group)
      fil.clear()
      res.disposeAll()
      if (ready) void renderer.dispose()
      el.replaceChildren()
      onSettling(false)
    }
  }, [rawNodes, edges, clusters, onSelect, onSettling, centerRef, focusRef, root])

  const toggleRecord = () => {
    if (recording) {
      setRecording(false)
    } else {
      recordSamplesRef.current = []
      setCopied(false)
      setRecording(true)
    }
  }

  const copyReport = async () => {
    if (!perfSnap) return
    const payload = {
      ...perfSnap,
      samples: recordSamplesRef.current.length > 0 ? recordSamplesRef.current : liveSamplesRef.current,
    }
    try {
      await navigator.clipboard.writeText(JSON.stringify(payload, null, 2))
      setCopied(true)
      setTimeout(() => setCopied(false), 1800)
    } catch {
      // ignore clipboard denial
    }
  }

  return (
    <div className="graph-scene-wrap">
      <div className="graph-canvas" ref={host} />
      {ctxMenu && (
        <div
          className="graph-ctx-menu"
          style={{ left: `${ctxMenu.x}px`, top: `${ctxMenu.y}px` }}
          role="menu"
        >
          <button
            type="button"
            className="graph-ctx-item"
            role="menuitem"
            onClick={() => {
              setDebugOpen((o) => !o)
              setCtxMenu(null)
            }}
          >
            <ActivityIcon size={14} />
            <span>{debugOpen ? t('graph.debugClose') : t('graph.debugOpen')}</span>
          </button>
          <button
            type="button"
            className="graph-ctx-item"
            role="menuitem"
            onClick={() => {
              centerRef.current()
              setCtxMenu(null)
            }}
          >
            <CrosshairIcon size={14} />
            <span>{t('graph.center')}</span>
          </button>
        </div>
      )}
      {debugOpen && perfSnap && (
        <aside className="graph-debug-panel" aria-label={t('graph.debugTitle')}>
          <header className="graph-debug-head">
            <div className="graph-debug-title">
              <span className="term-section-head">{t('graph.debugTitle')}</span>
              <span className="badge">{perfSnap.backend}</span>
            </div>
            <div className="actions">
              <button
                type="button"
                className={`button small${recording ? ' danger' : ''}`}
                onClick={toggleRecord}
              >
                <span className={`rec-dot${recording ? ' active' : ''}`} aria-hidden="true" />
                <span>{recording ? `${t('graph.debugStop')} (${perfSnap.recordedCount})` : t('graph.debugRecord')}</span>
              </button>
              <button
                type="button"
                className="icon-btn small ghost"
                onClick={() => void copyReport()}
                aria-label={copied ? t('graph.debugCopied') : t('graph.debugCopy')}
                data-tip={copied ? t('graph.debugCopied') : t('graph.debugCopy')}
              >
                {copied ? <CheckIcon size={13} /> : <CopyIcon size={13} />}
              </button>
              <button
                type="button"
                className="icon-btn small ghost"
                onClick={() => setDebugOpen(false)}
                aria-label={t('common.close')}
                data-tip={t('common.close')}
              >
                <CloseIcon size={13} />
              </button>
            </div>
          </header>

          <div className="graph-debug-stats">
            <div>
              <small className="muted">FPS</small>
              <strong>{perfSnap.fps || '–'}</strong>
            </div>
            <div>
              <small className="muted">AVG / P95</small>
              <strong>
                {perfSnap.avgMs.toFixed(1)} / {perfSnap.p95Ms.toFixed(1)} ms
              </strong>
            </div>
            <div>
              <small className="muted">DRAW CALLS</small>
              <strong>{perfSnap.drawCalls}</strong>
            </div>
            <div>
              <small className="muted">TRIS / LINES</small>
              <strong>
                {perfSnap.triangles.toLocaleString()} / {perfSnap.lines.toLocaleString()}
              </strong>
            </div>
          </div>

          <div className="graph-debug-bars" aria-hidden="true">
            {perfSnap.recentTotals.map((ms, idx) => {
              const h = Math.max(2, Math.min(28, (ms / 33.3) * 28))
              const tone = ms >= 33.3 ? 'bad' : ms >= 16.6 ? 'warn' : 'ok'
              return <span key={idx} className={`graph-debug-bar ${tone}`} style={{ height: `${h}px` }} />
            })}
          </div>

          <div className="graph-debug-table">
            {perfSnap.phases.map((p) => (
              <div key={p.key} className="graph-debug-row">
                <span className="graph-debug-phase">{p.label}</span>
                <div className="graph-debug-track">
                  <span className="graph-debug-fill" style={{ width: `${p.pct.toFixed(1)}%` }} />
                </div>
                <span className="graph-debug-val">
                  {p.avgMs.toFixed(2)} ms <small className="muted">({p.maxMs.toFixed(1)})</small>
                </span>
              </div>
            ))}
          </div>
        </aside>
      )}
    </div>
  )
}

export function GraphControls({
  settling,
  truncated,
  loading,
  onReload,
  children,
}: {
  settling: boolean
  truncated?: boolean
  loading: boolean
  onReload: () => void
  children?: ReactNode
}) {
  const { t } = useI18n()
  return (
    <div className="graph-controls">
      {settling && <small className="graph-pill muted">{t('graph.layout')}</small>}
      {truncated && <small className="graph-pill warn">{t('graph.truncated5k')}</small>}
      <button
        type="button"
        className={`graph-icon-btn graph-reload${loading || settling ? ' spinning' : ''}`}
        onClick={onReload}
        disabled={loading}
        aria-label={t('graph.reload')}
        data-tip={t('graph.reload')}
        data-tip-pos="bottom-end"
      >
        <RefreshIcon size={16} />
      </button>
      {children}
    </div>
  )
}

export function GraphCenterButton({
  onCenter,
  wasdEnabled = false,
  onToggleWasd,
}: {
  onCenter: () => void
  wasdEnabled?: boolean
  onToggleWasd?: () => void
}) {
  const { t } = useI18n()
  const centerBtn = (
    <button
      type="button"
      className="graph-icon-btn graph-center"
      onClick={onCenter}
      aria-label={t('graph.center')}
      data-tip={t('graph.center')}
      data-tip-pos="top-end"
    >
      <CrosshairIcon size={16} />
    </button>
  )
  const isTouchDevice =
    embedded || (typeof window !== 'undefined' && window.matchMedia?.('(pointer: coarse)').matches)
  if (!onToggleWasd || isTouchDevice) return centerBtn
  return (
    <div className="graph-bottom-controls">
      {wasdEnabled && <small className="graph-pill muted">{t('graph.wasdHint')}</small>}
      <button
        type="button"
        className={`graph-icon-btn${wasdEnabled ? ' active' : ''}`}
        onClick={onToggleWasd}
        aria-pressed={wasdEnabled}
        aria-label={wasdEnabled ? t('graph.wasdOn') : t('graph.wasdOff')}
        data-tip={wasdEnabled ? t('graph.wasdOn') : t('graph.wasdOff')}
        data-tip-pos="top-end"
      >
        <KeyboardIcon size={16} />
      </button>
      {centerBtn}
    </div>
  )
}
