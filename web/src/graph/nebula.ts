// Nebula-Darstellung des Graphen: kleine, halbtransparente Formen je Typ und
// Themen als weiche Farbwolken (Sprites), die ineinander verlaufen.
// Alles teilt Geometrien, Materialien und eine Textur, damit es auf Handys flüssig bleibt.
import * as THREE from 'three'
import type { CodeSymbolKind, NodeKind } from '../api.ts'

// Rosé als Leitfarbe, der Rest gedeckt und auf Dunkel abgestimmt. Mehr als acht Themen werden grau.
export const TOPICS = ['#f28db2', '#9d8cf2', '#5ec8d8', '#f2b880', '#7fd6a4', '#e86f8f', '#8fb8f2', '#d9a0e8']
export const MUTED = '#4a4f63'

export const glowLinkMaterial = new THREE.MeshBasicMaterial({
  color: '#ffffff',
  transparent: true,
  opacity: 0.92,
})

// Höchstzahl an Wolken-Sprites: begrenzt Überzeichnung (Fill-Rate) auf schwachen GPUs.
const MAX_PUFFS = 1500
const PUFF_SIZE = 80
const PUFF_OPACITY = 0.15

export type ShapeKind = NodeKind | CodeSymbolKind

type Node = {
  id: string
  kind: ShapeKind
  degree: number
  cluster?: number | null
  x?: number
  y?: number
  z?: number
  /** Von 3d-force-graph gesetzt: das Objekt aus nodeObject. */
  __threeObj?: THREE.Object3D
}

const sphere = new THREE.SphereGeometry(1, 12, 8)
const octahedron = new THREE.OctahedronGeometry(1.25)
const tetrahedron = new THREE.TetrahedronGeometry(1.4)
const box = new THREE.BoxGeometry(1.3, 1.3, 1.3)
const dodecahedron = new THREE.DodecahedronGeometry(1.3)

const geometries: Record<ShapeKind, THREE.BufferGeometry> = {
  note: sphere,
  knowledge: octahedron,
  entity: tetrahedron,
  tag: box,
  code: dodecahedron,
  file: box,
  class: octahedron,
  struct: octahedron,
  function: sphere,
  method: sphere,
  docs: tetrahedron,
  other: tetrahedron,
}

const materials = new Map<string, THREE.MeshLambertMaterial>()
function material(color: string, dim: boolean, bright: boolean) {
  const key = `${color}|${dim}|${bright}`
  let m = materials.get(key)
  if (!m) {
    m = new THREE.MeshLambertMaterial({
      color,
      emissive: color,
      emissiveIntensity: bright ? 0.8 : dim ? 0.15 : 0.35,
      transparent: true,
      opacity: bright ? 1 : dim ? 0.12 : 0.8,
    })
    materials.set(key, m)
  }
  return m
}

let puffTexture: THREE.Texture | null = null
function texture() {
  if (puffTexture) return puffTexture
  const c = document.createElement('canvas')
  c.width = c.height = 64
  const g = c.getContext('2d')!
  const grad = g.createRadialGradient(32, 32, 0, 32, 32, 32)
  grad.addColorStop(0, 'rgba(255,255,255,1)')
  grad.addColorStop(0.35, 'rgba(255,255,255,0.45)')
  grad.addColorStop(1, 'rgba(255,255,255,0)')
  g.fillStyle = grad
  g.fillRect(0, 0, 64, 64)
  puffTexture = new THREE.CanvasTexture(c)
  return puffTexture
}

const puffMaterials = new Map<string, THREE.SpriteMaterial>()
function puffMaterial(color: string, opacity: number) {
  const key = `${color}|${opacity}`
  let m = puffMaterials.get(key)
  if (!m) {
    m = new THREE.SpriteMaterial({
      map: texture(),
      color,
      opacity,
      transparent: true,
      // Normal statt additiv: dichte Stellen werden satter, aber nicht weiß.
      blending: THREE.NormalBlending,
      depthWrite: false,
    })
    puffMaterials.set(key, m)
  }
  return m
}

const noRaycast = () => {}

// Stabiler Pseudozufall je Knoten, damit die Wolken bei jedem Rendern gleich aussehen.
function hash(id: string) {
  let h = 2166136261
  for (let i = 0; i < id.length; i++) h = Math.imul(h ^ id.charCodeAt(i), 16777619)
  return ((h >>> 0) % 1000) / 1000
}

export function topicColor(cluster: number | null | undefined) {
  return cluster == null ? MUTED : (TOPICS[cluster] ?? MUTED)
}

export const NODE_LIGHT = '#fbd3e0'
export const NODE_SELECTED = '#ffffff'

export function edgeKey(a: string, b: string, relation: string) {
  return a < b ? `${a}|${b}|${relation}` : `${b}|${a}|${relation}`
}

export function nodeStyleForHighlight(
  id: string,
  highlight: { selectedId: string; nodes: Set<string> } | null,
  puffEvery: number,
): NodeStyle {
  if (!highlight) return { color: NODE_LIGHT, dim: false, bright: false, scale: 1, puffEvery }
  if (id === highlight.selectedId) {
    return { color: NODE_SELECTED, dim: false, bright: true, scale: 1.3, puffEvery }
  }
  if (highlight.nodes.has(id)) {
    return { color: NODE_LIGHT, dim: false, bright: true, scale: 1.08, puffEvery }
  }
  return { color: NODE_LIGHT, dim: true, bright: false, scale: 0.9, puffEvery }
}

export interface NodeStyle {
  color: string
  dim: boolean
  bright: boolean
  scale?: number
  /** Jeder wievielte Knoten eines Themas eine Wolke trägt (1 = jeder). */
  puffEvery: number
}

export function nodeSize(degree: number) {
  return 1.6 + Math.sqrt(degree) * 0.7
}

/** Form je Typ, dazu ein Wolken-Sprite in der Themenfarbe als Kind (bewegt sich mit). */
export function nodeObject(n: Node, s: NodeStyle) {
  const group = new THREE.Group()
  const mesh = new THREE.Mesh(geometries[n.kind] ?? tetrahedron, material(s.color, s.dim, s.bright))
  mesh.scale.setScalar(nodeSize(n.degree) * (s.scale ?? 1))
  mesh.userData.nodeMesh = true
  group.add(mesh)

  const h = hash(n.id)
  if (n.cluster != null && TOPICS[n.cluster] && Math.floor(h * 1000) % s.puffEvery === 0) {
    const baseOpacity = Math.round((PUFF_OPACITY * (0.7 + 0.6 * h)) * 100) / 100
    const sprite = new THREE.Sprite(puffMaterial(TOPICS[n.cluster], s.dim ? 0.03 : baseOpacity))
    // Startgröße; TopicOverlay.update passt sie an die Ausdehnung des Themas an.
    sprite.userData.puff = (0.75 + 0.6 * h) * Math.sqrt(s.puffEvery)
    sprite.userData.puffOpacity = baseOpacity
    sprite.scale.setScalar(PUFF_SIZE * sprite.userData.puff)
    sprite.raycast = noRaycast // Wolken dürfen keine Taps abfangen
    sprite.renderOrder = -1
    group.add(sprite)
  }
  return group
}

/** Passt bestehende Knoten-Meshes und Wolken ohne Neuaufbau der Objekte an. */
export function applyNodeStyle(n: Node, s: NodeStyle) {
  for (const child of n.__threeObj?.children ?? []) {
    if (child.userData.nodeMesh) {
      const mesh = child as THREE.Mesh
      mesh.material = material(s.color, s.dim, s.bright)
      mesh.scale.setScalar(nodeSize(n.degree) * (s.scale ?? 1))
    } else if (child.userData.puff && n.cluster != null && TOPICS[n.cluster]) {
      const sprite = child as THREE.Sprite
      const baseOpacity = (sprite.userData.puffOpacity as number | undefined) ?? PUFF_OPACITY
      sprite.material = puffMaterial(TOPICS[n.cluster], s.dim ? 0.03 : baseOpacity)
    }
  }
}

export function puffStride(nodes: Node[]) {
  const clustered = nodes.filter((n) => n.cluster != null).length
  return Math.max(1, Math.ceil(clustered / MAX_PUFFS))
}

const labelTextures = new Map<string, { map: THREE.Texture; aspect: number }>()
function labelTexture(text: string, color: string) {
  const key = `${color}|${text}`
  let t = labelTextures.get(key)
  if (!t) {
    const c = document.createElement('canvas')
    const g = c.getContext('2d')!
    const font = '600 48px system-ui, -apple-system, "Segoe UI", Roboto, sans-serif'
    g.font = font
    const tw = Math.ceil(g.measureText(text).width)
    const padX = 28
    const dotR = 10
    const gap = 16
    const pillH = 74
    const pillY = (96 - pillH) / 2
    const w = tw + padX * 2 + dotR * 2 + gap
    c.width = w
    c.height = 96

    // Dunkles Pill-Badge mit Themen-Akzent für klaren Kontrast auf jeder Wolke.
    const bx = 4
    const bw = w - 8
    const r = pillH / 2
    g.beginPath()
    g.roundRect(bx, pillY, bw, pillH, r)
    g.fillStyle = 'rgba(13, 15, 21, 0.88)'
    g.fill()
    g.save()
    g.globalAlpha = 0.8
    g.lineWidth = 2.5
    g.strokeStyle = color
    g.stroke()
    g.restore()

    g.beginPath()
    g.arc(bx + padX + dotR, 48, dotR, 0, Math.PI * 2)
    g.fillStyle = color
    g.fill()

    g.font = font
    g.textAlign = 'left'
    g.textBaseline = 'middle'
    g.fillStyle = '#f5f7fc'
    g.fillText(text, bx + padX + dotR * 2 + gap, 49)

    const map = new THREE.CanvasTexture(c)
    map.colorSpace = THREE.SRGBColorSpace
    t = { map, aspect: w / 96 }
    labelTextures.set(key, t)
  }
  return t
}

const MAX_LABEL_PX = 40
const _camDir = new THREE.Vector3()
const _toLabel = new THREE.Vector3()

interface LabelItem {
  sprite: THREE.Sprite
  center: THREE.Vector3
  spread: number
  baseH: number
  aspect: number
}

/**
 * Überlagerung je Thema: Name mitten in der Wolke und Gasfäden zwischen
 * verlinkten Themen (Sprites entlang der Linie zwischen den Schwerpunkten,
 * dichter je mehr Kanten die Themen verbinden).
 */
export class TopicOverlay {
  readonly group = new THREE.Group()
  private labels: LabelItem[] = []

  clear() {
    for (const c of this.group.children) if (c.userData.label) (c as THREE.Sprite).material.dispose()
    this.group.clear()
    this.labels = []
  }

  update(nodes: Node[], edges: { src: string; dst: string }[], highlighted: Set<string> | null, names: Map<number, string> | string[]) {
    this.clear()
    const sum = new Map<number, { x: number; y: number; z: number; n: number; active: boolean }>()
    const byId = new Map<string, Node>()
    for (const n of nodes) {
      byId.set(n.id, n)
      if (n.cluster == null || !TOPICS[n.cluster]) continue
      const s = sum.get(n.cluster) ?? { x: 0, y: 0, z: 0, n: 0, active: false }
      s.x += n.x ?? 0
      s.y += n.y ?? 0
      s.z += n.z ?? 0
      s.n++
      if (highlighted?.has(n.id)) s.active = true
      sum.set(n.cluster, s)
    }
    for (const [c, s] of sum) {
      const name = names instanceof Map ? names.get(c) : names[c]
      if (!name || s.n < 2) continue
      const center = new THREE.Vector3(s.x / s.n, s.y / s.n, s.z / s.n)
      let spread = 0
      for (const n of nodes) {
        if (n.cluster === c) spread += center.distanceTo(new THREE.Vector3(n.x ?? 0, n.y ?? 0, n.z ?? 0))
      }
      spread /= s.n
      // Wolke so groß wie das Thema: dicht in der Mitte, nur die Ränder überlappen.
      const puff = Math.max(30, spread * 2.6)
      for (const n of nodes) {
        if (n.cluster !== c) continue
        for (const child of n.__threeObj?.children ?? []) {
          if (child.userData.puff) child.scale.setScalar(puff * child.userData.puff)
        }
      }
      const { map, aspect } = labelTexture(name, TOPICS[c])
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
      this.labels.push({ sprite, center, spread, baseH, aspect })
    }
    const pairs = new Map<string, number>()
    for (const e of edges) {
      const a = byId.get(e.src)?.cluster
      const b = byId.get(e.dst)?.cluster
      if (a == null || b == null || a === b || !sum.has(a) || !sum.has(b)) continue
      const k = a < b ? `${a}-${b}` : `${b}-${a}`
      pairs.set(k, (pairs.get(k) ?? 0) + 1)
    }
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
      for (let i = 1; i < steps; i++) {
        const t = i / steps
        const sprite = new THREE.Sprite(puffMaterial(t < 0.5 ? TOPICS[a] : TOPICS[b], off ? 0.02 : Math.round(0.12 * strength * 100) / 100))
        sprite.position.lerpVectors(from, to, t)
        sprite.scale.setScalar(30 + 20 * strength)
        sprite.raycast = noRaycast
        sprite.renderOrder = -1
        this.group.add(sprite)
      }
    }
  }

  /** Begrenzt die Bildschirmgröße der Themen-Labels und blendet sie bei Auswahl oder im Inneren einer Wolke aus. */
  updateLabels(camera: THREE.Camera, viewportHeight: number, hasHighlight: boolean) {
    if (hasHighlight || viewportHeight <= 0) {
      for (const item of this.labels) {
        item.sprite.visible = false
        item.sprite.material.opacity = 0
      }
      return
    }
    const fov = camera instanceof THREE.PerspectiveCamera ? camera.fov : 75
    const tanHalf = Math.tan(THREE.MathUtils.degToRad(fov) / 2)
    _camDir.set(0, 0, -1).applyQuaternion(camera.quaternion)

    for (const item of this.labels) {
      const depth = _toLabel.subVectors(item.center, camera.position).dot(_camDir)
      if (depth <= 1) {
        item.sprite.visible = false
        continue
      }
      const dist = camera.position.distanceTo(item.center)
      const inner = Math.max(30, item.spread * 1.2)
      const outer = Math.max(60, item.spread * 2.2)
      if (dist <= inner) {
        item.sprite.visible = false
        continue
      }
      const fade = dist >= outer ? 1 : (dist - inner) / (outer - inner)
      const opacity = 0.96 * fade
      if (opacity < 0.02) {
        item.sprite.visible = false
        continue
      }
      item.sprite.visible = true
      item.sprite.material.opacity = opacity
      const maxWorldH = (MAX_LABEL_PX / viewportHeight) * 2 * depth * tanHalf
      const h = Math.min(item.baseH, maxWorldH)
      item.sprite.scale.set(h * item.aspect, h, 1)
    }
  }
}
