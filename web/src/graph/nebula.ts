// Nebula-Darstellung des Graphen: kleine, halbtransparente Formen je Typ und
// Themen als weiche Farbwolken (Sprites), die ineinander verlaufen.
// Alles teilt Geometrien, Materialien und eine Textur, damit es auf Handys flüssig bleibt.
import * as THREE from 'three'
import type { NodeKind } from '../api.ts'

// Rosé als Leitfarbe, der Rest gedeckt und auf Dunkel abgestimmt. Mehr als acht Themen werden grau.
export const TOPICS = ['#f28db2', '#9d8cf2', '#5ec8d8', '#f2b880', '#7fd6a4', '#e86f8f', '#8fb8f2', '#d9a0e8']
export const MUTED = '#4a4f63'

// Höchstzahl an Wolken-Sprites: begrenzt Überzeichnung (Fill-Rate) auf schwachen GPUs.
const MAX_PUFFS = 1500
const PUFF_SIZE = 80
const PUFF_OPACITY = 0.15

type Node = {
  id: string
  kind: NodeKind
  degree: number
  cluster?: number | null
  x?: number
  y?: number
  z?: number
  /** Von 3d-force-graph gesetzt: das Objekt aus nodeObject. */
  __threeObj?: THREE.Object3D
}

const geometries: Record<NodeKind, THREE.BufferGeometry> = {
  note: new THREE.SphereGeometry(1, 12, 8),
  knowledge: new THREE.OctahedronGeometry(1.25),
  entity: new THREE.TetrahedronGeometry(1.4),
  tag: new THREE.BoxGeometry(1.3, 1.3, 1.3),
}

const materials = new Map<string, THREE.MeshLambertMaterial>()
function material(color: string, dim: boolean) {
  const key = `${color}|${dim}`
  let m = materials.get(key)
  if (!m) {
    m = new THREE.MeshLambertMaterial({
      color,
      emissive: color,
      emissiveIntensity: 0.35,
      transparent: true,
      opacity: dim ? 0.12 : 0.85,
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

export interface NodeStyle {
  color: string
  dim: boolean
  /** Jeder wievielte Knoten eines Themas eine Wolke trägt (1 = jeder). */
  puffEvery: number
  focus: number | null
}

export function nodeSize(degree: number) {
  return 1.6 + Math.sqrt(degree) * 0.7
}

/** Form je Typ, dazu ein Wolken-Sprite in der Themenfarbe als Kind (bewegt sich mit). */
export function nodeObject(n: Node, s: NodeStyle) {
  const group = new THREE.Group()
  const mesh = new THREE.Mesh(geometries[n.kind], material(s.color, s.dim))
  mesh.scale.setScalar(nodeSize(n.degree))
  group.add(mesh)

  const h = hash(n.id)
  if (n.cluster != null && TOPICS[n.cluster] && Math.floor(h * 1000) % s.puffEvery === 0) {
    const off = s.focus !== null && s.focus !== n.cluster
    const sprite = new THREE.Sprite(
      puffMaterial(TOPICS[n.cluster], off ? 0.025 : Math.round((PUFF_OPACITY * (0.7 + 0.6 * h)) * 100) / 100),
    )
    // Startgröße; TopicOverlay.update passt sie an die Ausdehnung des Themas an.
    sprite.userData.puff = (0.75 + 0.6 * h) * Math.sqrt(s.puffEvery)
    sprite.scale.setScalar(PUFF_SIZE * sprite.userData.puff)
    sprite.raycast = noRaycast // Wolken dürfen keine Taps abfangen
    sprite.renderOrder = -1
    group.add(sprite)
  }
  return group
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
    // Weiße Schrift auf dunkler Pille mit Rand in der Themenfarbe: auf jeder Wolke lesbar.
    const c = document.createElement('canvas')
    const g = c.getContext('2d')!
    const font = '600 60px system-ui, -apple-system, "Segoe UI", Roboto, sans-serif'
    const h = 104
    g.font = font
    const w = Math.ceil(g.measureText(text).width) + 72
    c.width = w
    c.height = h
    const r = 40
    g.beginPath()
    g.roundRect(6, 6, w - 12, h - 12, r)
    g.fillStyle = 'rgba(13,15,21,0.78)'
    g.fill()
    g.lineWidth = 4
    g.strokeStyle = color
    g.stroke()
    g.font = font
    g.textAlign = 'center'
    g.textBaseline = 'middle'
    g.fillStyle = '#ffffff'
    g.fillText(text, w / 2, h / 2 + 3)
    const map = new THREE.CanvasTexture(c)
    map.colorSpace = THREE.SRGBColorSpace
    t = { map, aspect: w / h }
    labelTextures.set(key, t)
  }
  return t
}

/**
 * Überlagerung je Thema: Name mitten in der Wolke und Gasfäden zwischen
 * verlinkten Themen (Sprites entlang der Linie zwischen den Schwerpunkten,
 * dichter je mehr Kanten die Themen verbinden).
 */
export class TopicOverlay {
  readonly group = new THREE.Group()

  update(nodes: Node[], edges: { src: string; dst: string }[], focus: number | null, names: string[]) {
    for (const c of this.group.children) if (c.userData.label) (c as THREE.Sprite).material.dispose()
    this.group.clear()
    const sum = new Map<number, { x: number; y: number; z: number; n: number }>()
    const byId = new Map<string, Node>()
    for (const n of nodes) {
      byId.set(n.id, n)
      if (n.cluster == null || !TOPICS[n.cluster]) continue
      const s = sum.get(n.cluster) ?? { x: 0, y: 0, z: 0, n: 0 }
      s.x += n.x ?? 0
      s.y += n.y ?? 0
      s.z += n.z ?? 0
      s.n++
      sum.set(n.cluster, s)
    }
    for (const [c, s] of sum) {
      const name = names[c]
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
          opacity: focus !== null && focus !== c ? 0.3 : 1,
          depthTest: false,
          depthWrite: false,
          // Feste Bildschirmgröße: beim Zoomen weder winzig noch riesig.
          sizeAttenuation: false,
        }),
      )
      const h = 0.022
      sprite.scale.set(h * aspect, h, 1)
      sprite.position.copy(center)
      sprite.raycast = noRaycast
      sprite.renderOrder = 10
      sprite.userData.label = true
      this.group.add(sprite)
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
      const off = focus !== null && focus !== a && focus !== b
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
}
