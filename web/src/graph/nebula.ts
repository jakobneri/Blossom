// Nebula-Darstellung des Graphen (ADR 0012): alle Darstellungs-Konstanten kommen aus SettingsValues.
// Geometrien, Cloud-Instanzen und Materialien bleiben gecacht/gebatcht für minimale Draw-Calls (WebGPU + WebGL2).
import * as THREE from 'three'
import { MeshBasicNodeMaterial } from 'three/webgpu'
import { Discard, Fn, color, dot, float, fwidth, max, smoothstep, sqrt, uv, vec3, vec4 } from 'three/tsl'
import type { CodeSymbolKind, NodeKind, SettingsValues, ShapeOption } from '../api.ts'

// Rein technische Textur- und Rastergrößen (keine Darstellungseinstellungen).
const PUFF_TEXTURE_SIZE = 64
const LABEL_CANVAS_HEIGHT = 96
const LABEL_FONT_PX = 48
const LABEL_PAD_X = 28
const LABEL_DOT_R = 10
const LABEL_GAP = 16
const LABEL_PILL_H = 74
const DEFAULT_PUFF_BASE_SIZE = 80

export type ShapeKind = NodeKind | CodeSymbolKind

export type NebulaNode = {
  id: string
  kind: ShapeKind
  degree: number
  cluster?: number | null
  /** Themen-Pfad von oben nach unten (Unterthemen, ADR 0017). */
  topic_path?: number[]
  x?: number
  y?: number
  z?: number
}

export const sphereQuadGeometry = new THREE.PlaneGeometry(2, 2)

const _imposterLightDir = vec3(0.36, 0.6, 0.71)

/**
 * Analytischer 2-Dreieck-Imposter-Shader für mathematisch perfekte Kugeln
 * (spart ~96 % der Dreiecke pro Sphere-Knoten, läuft nativ auf WebGPU & WebGL2).
 */
export function createSphereImposterMaterial(
  hexColor: string,
  opacity: number,
  emissiveIntensity: number,
): MeshBasicNodeMaterial {
  const baseCol = color(new THREE.Color(hexColor))
  const emissiveAmt = float(emissiveIntensity)
  const alphaAmt = float(opacity)

  const mat = new MeshBasicNodeMaterial({
    transparent: opacity < 0.99,
    alphaTest: opacity < 0.99 ? 0 : 0.01,
    side: THREE.DoubleSide,
  })
  mat.colorNode = Fn(() => {
    const p = uv().mul(2.0).sub(1.0)
    const r2 = dot(p, p)
    Discard(r2.greaterThan(1.0))
    const z = sqrt(max(0.0, float(1.0).sub(r2)))
    const n = vec3(p.x, p.y, z)
    const diff = max(0.0, dot(n, _imposterLightDir))
    const rim = float(1.0).sub(z).mul(0.18)
    const shade = float(0.45).add(diff.mul(0.55)).add(emissiveAmt).add(rim)
    const edge = float(1.0).sub(smoothstep(float(1.0).sub(fwidth(r2).mul(1.5)), 1.0, r2))
    return vec4(baseCol.mul(shade), alphaAmt.mul(edge))
  })()
  return mat
}

export const geometries: Record<ShapeOption, THREE.BufferGeometry> = {
  sphere: new THREE.SphereGeometry(1, 12, 8),
  octahedron: new THREE.OctahedronGeometry(1.25),
  tetrahedron: new THREE.TetrahedronGeometry(1.4),
  box: new THREE.BoxGeometry(1.3, 1.3, 1.3),
  dodecahedron: new THREE.DodecahedronGeometry(1.3),
  icosahedron: new THREE.IcosahedronGeometry(1.25),
  cone: new THREE.ConeGeometry(1.1, 2.0, 10),
  cylinder: new THREE.CylinderGeometry(0.95, 0.95, 1.9, 12),
  torus: new THREE.TorusGeometry(0.95, 0.36, 10, 18),
}

export function resolveShapeName(kind: ShapeKind, values: SettingsValues): ShapeOption {
  switch (kind) {
    case 'note':
      return values.graph.shapes.note
    case 'knowledge':
      return values.graph.shapes.knowledge
    case 'entity':
      return values.graph.shapes.entity
    case 'tag':
      return values.graph.shapes.tag
    case 'code':
      return values.graph.shapes.code
    case 'file':
      return values.code.shapes.file
    case 'class':
    case 'struct':
      return values.code.shapes.class
    case 'function':
    case 'method':
      return values.code.shapes.function
    case 'docs':
    case 'other':
      return values.code.shapes.other
  }
}

let puffTexture: THREE.Texture | null = null
export function getPuffTexture(): THREE.Texture {
  if (puffTexture) return puffTexture
  const c = document.createElement('canvas')
  c.width = c.height = PUFF_TEXTURE_SIZE
  const g = c.getContext('2d')!
  const half = PUFF_TEXTURE_SIZE / 2
  const grad = g.createRadialGradient(half, half, 0, half, half, half)
  grad.addColorStop(0, 'rgba(255,255,255,0.85)')
  grad.addColorStop(0.3, 'rgba(255,255,255,0.35)')
  grad.addColorStop(0.65, 'rgba(255,255,255,0.08)')
  grad.addColorStop(1, 'rgba(255,255,255,0)')
  g.fillStyle = grad
  g.fillRect(0, 0, PUFF_TEXTURE_SIZE, PUFF_TEXTURE_SIZE)
  puffTexture = new THREE.CanvasTexture(c)
  return puffTexture
}

const noRaycast = () => {}

/** Gecachte Label-Texturen je Scene; alte Einträge werden beim Einstellungswechsel entsorgt. */
export class NebulaResources {
  private labelTextures = new Map<string, { map: THREE.Texture; aspect: number }>()
  private usedLabels = new Set<string>()

  beginPass() {
    this.usedLabels.clear()
  }

  endPass() {
    for (const [k, t] of this.labelTextures) {
      if (!this.usedLabels.has(k)) {
        t.map.dispose()
        this.labelTextures.delete(k)
      }
    }
  }

  labelTexture(
    text: string,
    accentColor: string,
    fontFamily: string,
    fontWeight: number,
    textColor: string,
    pillBg: string,
  ): { map: THREE.Texture; aspect: number } {
    const key = `${accentColor}|${fontFamily}|${fontWeight}|${textColor}|${pillBg}|${text}`
    this.usedLabels.add(key)
    let t = this.labelTextures.get(key)
    if (!t) {
      const c = document.createElement('canvas')
      const g = c.getContext('2d')!
      const font = `${fontWeight} ${LABEL_FONT_PX}px ${fontFamily}`
      g.font = font
      const tw = Math.ceil(g.measureText(text).width)
      const pillY = (LABEL_CANVAS_HEIGHT - LABEL_PILL_H) / 2
      const w = tw + LABEL_PAD_X * 2 + LABEL_DOT_R * 2 + LABEL_GAP
      c.width = w
      c.height = LABEL_CANVAS_HEIGHT

      const bx = 4
      const bw = w - 8
      const r = LABEL_PILL_H / 2
      g.beginPath()
      g.roundRect(bx, pillY, bw, LABEL_PILL_H, r)
      g.fillStyle = pillBg
      g.fill()
      g.save()
      g.globalAlpha = 0.8
      g.lineWidth = 2.5
      g.strokeStyle = accentColor
      g.stroke()
      g.restore()

      g.beginPath()
      g.arc(bx + LABEL_PAD_X + LABEL_DOT_R, LABEL_CANVAS_HEIGHT / 2, LABEL_DOT_R, 0, Math.PI * 2)
      g.fillStyle = accentColor
      g.fill()

      g.font = font
      g.textAlign = 'left'
      g.textBaseline = 'middle'
      g.fillStyle = textColor
      g.fillText(text, bx + LABEL_PAD_X + LABEL_DOT_R * 2 + LABEL_GAP, LABEL_CANVAS_HEIGHT / 2 + 1)

      const map = new THREE.CanvasTexture(c)
      map.colorSpace = THREE.SRGBColorSpace
      t = { map, aspect: w / LABEL_CANVAS_HEIGHT }
      this.labelTextures.set(key, t)
    }
    return t
  }

  disposeAll() {
    for (const t of this.labelTextures.values()) t.map.dispose()
    this.labelTextures.clear()
  }
}

// Stabiler Pseudozufall je Knoten, damit die Wolken bei jedem Rendern gleich aussehen.
function hash(id: string) {
  let h = 2166136261
  for (let i = 0; i < id.length; i++) h = Math.imul(h ^ id.charCodeAt(i), 16777619)
  return ((h >>> 0) % 1000) / 1000
}

export function topicColor(cluster: number | null | undefined, colors: SettingsValues['graph']['colors']): string {
  if (cluster == null || colors.topics.length === 0) return colors.muted
  const len = colors.topics.length
  return colors.topics[((cluster % len) + len) % len]
}

export function edgeKey(a: string, b: string, relation: string) {
  return a < b ? `${a}|${b}|${relation}` : `${b}|${a}|${relation}`
}

export interface NodeStyle {
  color: string
  dim: boolean
  bright: boolean
  selected: boolean
  opacity: number
  emissiveIntensity: number
  scale: number
  /** Jeder wievielte Knoten eines Themas eine Wolke trägt (1 = jeder, 0 = keine Wolken). */
  puffEvery: number
}

export function nodeStyleForHighlight(
  id: string,
  highlight: { selectedId: string; nodes: Set<string> } | null,
  puffEvery: number,
  nodesCfg: SettingsValues['graph']['nodes'],
  expired = false,
): NodeStyle {
  if (!highlight) {
    if (expired) {
      return {
        color: nodesCfg.color,
        dim: true,
        bright: false,
        selected: false,
        opacity: nodesCfg.opacity_dim,
        emissiveIntensity: nodesCfg.glow_dim,
        scale: nodesCfg.scale_dim,
        puffEvery,
      }
    }
    return {
      color: nodesCfg.color,
      dim: false,
      bright: false,
      selected: false,
      opacity: nodesCfg.opacity,
      emissiveIntensity: nodesCfg.glow,
      scale: 1,
      puffEvery,
    }
  }
  if (id === highlight.selectedId) {
    return {
      color: nodesCfg.color_selected,
      dim: false,
      bright: true,
      selected: true,
      opacity: nodesCfg.opacity_highlight,
      emissiveIntensity: nodesCfg.glow_highlight,
      scale: nodesCfg.scale_selected,
      puffEvery,
    }
  }
  if (highlight.nodes.has(id)) {
    return {
      color: nodesCfg.color,
      dim: false,
      bright: true,
      selected: false,
      opacity: nodesCfg.opacity_highlight,
      emissiveIntensity: nodesCfg.glow_highlight,
      scale: nodesCfg.scale_highlight,
      puffEvery,
    }
  }
  return {
    color: nodesCfg.color,
    dim: true,
    bright: false,
    selected: false,
    opacity: nodesCfg.opacity_dim,
    emissiveIntensity: nodesCfg.glow_dim,
    scale: nodesCfg.scale_dim,
    puffEvery,
  }
}

export function nodeSize(degree: number, nodesCfg: SettingsValues['graph']['nodes']) {
  return nodesCfg.size_base + Math.sqrt(degree) * nodesCfg.size_per_degree
}

export function puffStride(nodes: NebulaNode[], cloudsCfg: SettingsValues['graph']['clouds']) {
  if (!cloudsCfg.enabled || cloudsCfg.max_puffs <= 0) return 0
  const clustered = nodes.filter((n) => n.cluster != null).length
  return Math.max(1, Math.ceil(clustered / cloudsCfg.max_puffs))
}

const _camDir = new THREE.Vector3()
const _labelNdc = new THREE.Vector3()
const _toLabel = new THREE.Vector3()
const _billboardPos = new THREE.Vector3()
const _billboardScale = new THREE.Vector3()
const _billboardMat = new THREE.Matrix4()
const _tmpColor = new THREE.Color()

interface LabelItem {
  sprite: THREE.Sprite
  center: THREE.Vector3
  spread: number
  baseH: number
  aspect: number
  /** Oberthema: Unterthema-Labels erscheinen erst, wenn dessen Wolke nahe ist. */
  parent: number | null
  cluster: number
}

interface PuffInstance {
  index: number
  cluster: number
  position: THREE.Vector3
  baseScale: number
}

interface PuffBatch {
  mesh: THREE.InstancedMesh
  material: THREE.MeshBasicMaterial
  items: PuffInstance[]
}

interface ThreadInstance {
  index: number
  position: THREE.Vector3
  baseScale: number
}

interface ThreadBatch {
  mesh: THREE.InstancedMesh
  material: THREE.MeshBasicMaterial
  items: ThreadInstance[]
}

interface ClusterSpread {
  center: THREE.Vector3
  spread: number
}

/** Alle Themen eines Knotens: Pfad von oben nach unten, sonst nur sein Wurzel-Thema. */
function topicIds(n: NebulaNode): readonly number[] {
  if (n.topic_path?.length) return n.topic_path
  return n.cluster == null ? [] : [n.cluster]
}

/**
 * Überlagerung je Thema: Name mitten in der Wolke, gebatchte Nebula-Wolken (1-2 InstancedMeshes)
 * und gebatchte Gasfäden zwischen verlinkten Themen (1-2 InstancedMeshes).
 */
export class TopicOverlay {
  readonly group = new THREE.Group()
  private labels: LabelItem[] = []
  private clusterSpreads = new Map<number, ClusterSpread>()
  /** Themen mit Unterthemen: Übergang Ober- zu Unterthemen beginnt deutlich früher. */
  private parentIds = new Set<number>()
  private puffBatches: PuffBatch[] = []
  private threadBatches: ThreadBatch[] = []
  private billboardGeom = new THREE.PlaneGeometry(1, 1)

  clear() {
    for (const c of this.group.children) {
      if (c.userData.label) (c as THREE.Sprite).material.dispose()
    }
    for (const b of this.puffBatches) b.material.dispose()
    for (const b of this.threadBatches) b.material.dispose()
    this.group.clear()
    this.labels = []
    this.clusterSpreads.clear()
    this.parentIds.clear()
    this.puffBatches = []
    this.threadBatches = []
  }

  dispose() {
    this.clear()
    this.billboardGeom.dispose()
  }

  private buildBillboardBatch(opacity: number, count: number): { mesh: THREE.InstancedMesh; material: THREE.MeshBasicMaterial } {
    const material = new THREE.MeshBasicMaterial({
      map: getPuffTexture(),
      color: 0xffffff,
      transparent: true,
      opacity,
      blending: THREE.NormalBlending,
      depthWrite: false,
      side: THREE.DoubleSide,
    })
    const mesh = new THREE.InstancedMesh(this.billboardGeom, material, count)
    mesh.frustumCulled = false
    mesh.raycast = noRaycast
    mesh.renderOrder = -1
    return { mesh, material }
  }

  update(
    nodes: NebulaNode[],
    edges: { src: string; dst: string }[],
    highlighted: Set<string> | null,
    styles: readonly NodeStyle[],
    names: Map<number, string> | string[],
    values: SettingsValues,
    res: NebulaResources,
    parents?: Map<number, number | null>,
  ) {
    this.clear()
    const { clouds, labels: labelsCfg, colors } = values.graph
    if (colors.topics.length === 0) return

    const sum = new Map<number, { x: number; y: number; z: number; n: number; active: boolean }>()
    const byId = new Map<string, NebulaNode>()
    for (const n of nodes) {
      byId.set(n.id, n)
      for (const id of topicIds(n)) {
        const s = sum.get(id) ?? { x: 0, y: 0, z: 0, n: 0, active: false }
        s.x += n.x ?? 0
        s.y += n.y ?? 0
        s.z += n.z ?? 0
        s.n++
        if (highlighted?.has(n.id)) s.active = true
        sum.set(id, s)
      }
    }
    for (const p of parents?.values() ?? []) if (p != null) this.parentIds.add(p)
    const rootOf = (c: number) => {
      let cur = c
      for (let i = 0; i < 4; i++) {
        const p = parents?.get(cur)
        if (p == null) break
        cur = p
      }
      return cur
    }

    const puffSizeScale = clouds.puff_size / DEFAULT_PUFF_BASE_SIZE
    const clusterBasePuff = new Map<number, number>()
    for (const [c, s] of sum) {
      const full = names instanceof Map ? names.get(c) : names[c]
      const name = full && full.length > 24 ? `${full.slice(0, 23).trimEnd()}…` : full
      if (!name || s.n < 2) continue
      const center = new THREE.Vector3(s.x / s.n, s.y / s.n, s.z / s.n)
      let spread = 0
      for (const n of nodes) {
        if (topicIds(n).includes(c)) spread += center.distanceTo(_billboardPos.set(n.x ?? 0, n.y ?? 0, n.z ?? 0))
      }
      spread /= s.n
      this.clusterSpreads.set(c, { center, spread })
      // Puffs gehören nur zu Wurzel-Themen; Unterthemen bekommen nur ein Label.
      if (parents?.get(c) == null) {
        clusterBasePuff.set(c, Math.min(160, Math.max(24, spread * 1.75)) * puffSizeScale)
      }

      if (labelsCfg.enabled) {
        const accent = topicColor(rootOf(c), colors)
        const { map, aspect } = res.labelTexture(
          name,
          accent,
          labelsCfg.font,
          labelsCfg.font_weight,
          labelsCfg.text_color,
          labelsCfg.background,
        )
        const sprite = new THREE.Sprite(
          new THREE.SpriteMaterial({
            map,
            transparent: true,
            opacity: highlighted ? 0 : 0.96,
            depthTest: false,
            depthWrite: false,
          }),
        )
        const baseH = Math.max(11, spread * 0.72)
        sprite.scale.set(baseH * aspect, baseH, 1)
        sprite.position.copy(center)
        sprite.visible = highlighted === null
        sprite.raycast = noRaycast
        sprite.renderOrder = 10
        sprite.userData.label = true
        this.group.add(sprite)
        this.labels.push({ sprite, center, spread, baseH, aspect, parent: parents?.get(c) ?? null, cluster: c })
      }
    }

    // Node-Wolken pro Cluster gedeckelt & in max. 2 InstancedMeshes gebatcht (verhindert Overdraw-Blobs).
    if (clouds.enabled && clouds.max_puffs > 0) {
      const perClusterMax = Math.max(6, Math.min(24, Math.floor(clouds.max_puffs / Math.max(1, sum.size))))
      const clusterPuffCounts = new Map<number, number>()
      type RawPuff = { cluster: number; pos: THREE.Vector3; baseScale: number; color: string; dim: boolean }
      const activePuffs: RawPuff[] = []
      const dimPuffs: RawPuff[] = []
      for (let i = 0; i < nodes.length; i++) {
        const n = nodes[i]
        if (n.cluster == null) continue
        const count = clusterPuffCounts.get(n.cluster) ?? 0
        if (count >= perClusterMax) continue
        const clusterSize = sum.get(n.cluster)?.n ?? 1
        const clusterStride = Math.max(1, Math.ceil(clusterSize / perClusterMax))
        const h = hash(n.id)
        if (Math.floor(h * 1000) % clusterStride !== 0) continue
        clusterPuffCounts.set(n.cluster, count + 1)
        const factor = 0.72 + 0.45 * h
        const base = clusterBasePuff.get(n.cluster) ?? clouds.puff_size
        const entry: RawPuff = {
          cluster: n.cluster,
          pos: new THREE.Vector3(n.x ?? 0, n.y ?? 0, n.z ?? 0),
          baseScale: base * factor,
          color: topicColor(n.cluster, colors),
          dim: Boolean(styles[i]?.dim),
        }
        if (entry.dim) dimPuffs.push(entry)
        else activePuffs.push(entry)
      }

      const pushBatch = (list: RawPuff[], opacity: number) => {
        if (list.length === 0 || opacity <= 0) return
        const { mesh, material } = this.buildBillboardBatch(opacity, list.length)
        const items: PuffInstance[] = []
        for (let idx = 0; idx < list.length; idx++) {
          const p = list[idx]
          mesh.setColorAt(idx, _tmpColor.set(p.color))
          items.push({ index: idx, cluster: p.cluster, position: p.pos, baseScale: p.baseScale })
        }
        if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true
        this.group.add(mesh)
        this.puffBatches.push({ mesh, material, items })
      }

      pushBatch(activePuffs, clouds.puff_opacity)
      pushBatch(dimPuffs, clouds.puff_opacity_dim)
    }

    if (!clouds.threads || clouds.thread_opacity <= 0) return

    // Gasfäden zwischen verlinkten Themen ebenfalls in max. 2 InstancedMeshes batchen.
    const pairs = new Map<string, number>()
    for (const e of edges) {
      const a = byId.get(e.src)?.cluster
      const b = byId.get(e.dst)?.cluster
      if (a == null || b == null || a === b || !sum.has(a) || !sum.has(b)) continue
      const k = a < b ? `${a}-${b}` : `${b}-${a}`
      pairs.set(k, (pairs.get(k) ?? 0) + 1)
    }

    type RawThread = { pos: THREE.Vector3; baseScale: number; color: string }
    const activeThreads: RawThread[] = []
    const dimThreads: RawThread[] = []

    for (const [k, count] of pairs) {
      const [a, b] = k.split('-').map(Number)
      const pa = sum.get(a)!
      const pb = sum.get(b)!
      const from = new THREE.Vector3(pa.x / pa.n, pa.y / pa.n, pa.z / pa.n)
      const to = new THREE.Vector3(pb.x / pb.n, pb.y / pb.n, pb.z / pb.n)
      const len = from.distanceTo(to)
      const steps = Math.min(40, Math.max(4, Math.round(len / 12)))
      const strength = Math.min(1, 0.35 + Math.log2(1 + count) * 0.2)
      const off = highlighted !== null && !pa.active && !pb.active
      const colorA = topicColor(a, colors)
      const colorB = topicColor(b, colors)
      const scale = (30 + 20 * strength) * puffSizeScale
      for (let i = 1; i < steps; i++) {
        const t = i / steps
        const pos = new THREE.Vector3().lerpVectors(from, to, t)
        const item: RawThread = { pos, baseScale: scale, color: t < 0.5 ? colorA : colorB }
        if (off) dimThreads.push(item)
        else activeThreads.push(item)
      }
    }

    const pushThreadBatch = (list: RawThread[], opacity: number) => {
      if (list.length === 0 || opacity <= 0) return
      const { mesh, material } = this.buildBillboardBatch(opacity, list.length)
      const items: ThreadInstance[] = []
      for (let idx = 0; idx < list.length; idx++) {
        const p = list[idx]
        mesh.setColorAt(idx, _tmpColor.set(p.color))
        items.push({ index: idx, position: p.pos, baseScale: p.baseScale })
      }
      if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true
      this.group.add(mesh)
      this.threadBatches.push({ mesh, material, items })
    }

    pushThreadBatch(activeThreads, clouds.thread_opacity)
    pushThreadBatch(dimThreads, clouds.thread_opacity * 0.17)
  }

  /** Richtet Cloud-/Thread-Billboards zur Kamera aus und blendet Labels sowie dichte Wolken beim Heranzoomen aus. */
  updateLabels(
    camera: THREE.Camera,
    viewportHeight: number,
    hasHighlight: boolean,
    labelsCfg: SettingsValues['graph']['labels'],
  ) {
    // 1. Cluster-Puff-Instanzen zur Kamera ausrichten & bei Zoom-In sanft ausblenden.
    const clusterFade = new Map<number, number>()
    for (const [cid, cs] of this.clusterSpreads) {
      const dist = camera.position.distanceTo(cs.center)
      // Themen mit Unterthemen blenden früh um (Handy-Pinch: nicht erst bei Knoten-Nähe).
      const wide = this.parentIds.has(cid)
      const inner = wide ? Math.max(130, cs.spread * 4) : Math.max(25, cs.spread * 1.1)
      const outer = wide ? Math.max(300, cs.spread * 8) : Math.max(70, cs.spread * 2.5)
      const fade = dist >= outer ? 1 : dist <= inner ? 0 : (dist - inner) / (outer - inner)
      clusterFade.set(cid, fade)
    }

    for (const batch of this.puffBatches) {
      for (const item of batch.items) {
        const fade = clusterFade.get(item.cluster) ?? 1
        const s = fade <= 0.02 ? 0 : item.baseScale * fade
        _billboardScale.set(s, s, s)
        _billboardMat.compose(item.position, camera.quaternion, _billboardScale)
        batch.mesh.setMatrixAt(item.index, _billboardMat)
      }
      batch.mesh.instanceMatrix.needsUpdate = true
    }

    // 2. Gasfäden-Billboards zur Kamera ausrichten.
    for (const batch of this.threadBatches) {
      for (const item of batch.items) {
        _billboardScale.set(item.baseScale, item.baseScale, item.baseScale)
        _billboardMat.compose(item.position, camera.quaternion, _billboardScale)
        batch.mesh.setMatrixAt(item.index, _billboardMat)
      }
      batch.mesh.instanceMatrix.needsUpdate = true
    }

    // 3. Themen-Labels skalieren und ausblenden.
    if (!labelsCfg.enabled || hasHighlight || viewportHeight <= 0) {
      for (const item of this.labels) {
        item.sprite.visible = false
        item.sprite.material.opacity = 0
      }
      return
    }
    const fov = camera instanceof THREE.PerspectiveCamera ? camera.fov : 75
    const tanHalf = Math.tan(THREE.MathUtils.degToRad(fov) / 2)
    _camDir.set(0, 0, -1).applyQuaternion(camera.quaternion)

    const shown: { item: LabelItem; depth: number; h: number }[] = []
    for (const item of this.labels) {
      // Unterthema-Label: erst sichtbar, wenn die Kamera in die Oberthema-Wolke eintaucht.
      // Schärferer Übergang: Oberthema-Label klingt zuerst aus, dann kommen die Unterthemen.
      const gate =
        item.parent == null ? 1 : Math.min(1, Math.max(0, (0.7 - (clusterFade.get(item.parent) ?? 1)) / 0.3))
      if (gate <= 0.02) {
        item.sprite.visible = false
        continue
      }
      const depth = _toLabel.subVectors(item.center, camera.position).dot(_camDir)
      if (depth <= 1) {
        item.sprite.visible = false
        continue
      }
      const dist = camera.position.distanceTo(item.center)
      const wide = this.parentIds.has(item.cluster)
      const inner = wide ? Math.max(130, item.spread * 4) : Math.max(30, item.spread * 1.2)
      const outer = wide ? Math.max(300, item.spread * 8) : Math.max(60, item.spread * 2.2)
      if (dist <= inner) {
        item.sprite.visible = false
        continue
      }
      const rawFade = dist >= outer ? 1 : (dist - inner) / (outer - inner)
      const fade = wide ? Math.min(1, Math.max(0, (rawFade - 0.5) * 2)) : rawFade
      const opacity = 0.96 * fade * gate
      if (opacity < 0.02) {
        item.sprite.visible = false
        continue
      }
      item.sprite.visible = true
      item.sprite.material.opacity = opacity
      // Unterthema-Labels etwas kleiner als Hauptgruppen.
      const maxPx = item.parent == null ? labelsCfg.max_px : labelsCfg.max_px * 0.6
      const maxWorldH = (maxPx / viewportHeight) * 2 * depth * tanHalf
      const h = Math.min(item.baseH, maxWorldH)
      item.sprite.scale.set(h * item.aspect, h, 1)
      shown.push({ item, depth, h })
    }

    // Überlappende Labels auflösen: größere Themen haben Vorrang, der Rest erscheint, sobald
    // beim Heranzoomen Platz ist (nichts geht verloren, es wird nur gestaffelt sichtbar).
    if (!(camera instanceof THREE.PerspectiveCamera) || shown.length < 2) return
    const vw = viewportHeight * camera.aspect
    const pxPerWorld = (depth: number) => viewportHeight / (2 * depth * tanHalf)
    shown.sort((a, b) => b.item.spread - a.item.spread)
    const placed: { x0: number; y0: number; x1: number; y1: number }[] = []
    for (const { item, depth, h } of shown) {
      _labelNdc.copy(item.center).project(camera)
      const cx = (_labelNdc.x * 0.5 + 0.5) * vw
      const cy = (-_labelNdc.y * 0.5 + 0.5) * viewportHeight
      const k = pxPerWorld(depth)
      const hw = (h * item.aspect * k) / 2
      const hh = (h * k) / 2
      const r = { x0: cx - hw, y0: cy - hh, x1: cx + hw, y1: cy + hh }
      const hit = placed.some((q) => r.x0 < q.x1 && r.x1 > q.x0 && r.y0 < q.y1 && r.y1 > q.y0)
      if (hit) {
        item.sprite.visible = false
      } else {
        placed.push(r)
      }
    }
  }
}
