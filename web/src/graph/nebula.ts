// Nebula-Darstellung des Graphen (ADR 0012): alle Darstellungs-Konstanten kommen aus SettingsValues.
// Geometrien und Materialien bleiben gecacht; nicht mehr genutzte Materialien werden per dispose() freigegeben.
import * as THREE from 'three'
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

const geometries: Record<ShapeOption, THREE.BufferGeometry> = {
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
function texture(): THREE.Texture {
  if (puffTexture) return puffTexture
  const c = document.createElement('canvas')
  c.width = c.height = PUFF_TEXTURE_SIZE
  const g = c.getContext('2d')!
  const half = PUFF_TEXTURE_SIZE / 2
  const grad = g.createRadialGradient(half, half, 0, half, half, half)
  grad.addColorStop(0, 'rgba(255,255,255,1)')
  grad.addColorStop(0.35, 'rgba(255,255,255,0.45)')
  grad.addColorStop(1, 'rgba(255,255,255,0)')
  g.fillStyle = grad
  g.fillRect(0, 0, PUFF_TEXTURE_SIZE, PUFF_TEXTURE_SIZE)
  puffTexture = new THREE.CanvasTexture(c)
  return puffTexture
}

const noRaycast = () => {}

/** Gecachte Materialien und Label-Texturen je Scene; alte Einträge werden beim Einstellungswechsel entsorgt. */
export class NebulaResources {
  private materials = new Map<string, THREE.MeshLambertMaterial>()
  private usedMaterials = new Set<string>()
  private puffMaterials = new Map<string, THREE.SpriteMaterial>()
  private usedPuffs = new Set<string>()
  private labelTextures = new Map<string, { map: THREE.Texture; aspect: number }>()
  private usedLabels = new Set<string>()
  private glowMat: { key: string; mat: THREE.MeshBasicMaterial } | null = null

  beginPass() {
    this.usedMaterials.clear()
    this.usedPuffs.clear()
    this.usedLabels.clear()
  }

  endPass() {
    for (const [k, m] of this.materials) {
      if (!this.usedMaterials.has(k)) {
        m.dispose()
        this.materials.delete(k)
      }
    }
    for (const [k, m] of this.puffMaterials) {
      if (!this.usedPuffs.has(k)) {
        m.dispose()
        this.puffMaterials.delete(k)
      }
    }
    for (const [k, t] of this.labelTextures) {
      if (!this.usedLabels.has(k)) {
        t.map.dispose()
        this.labelTextures.delete(k)
      }
    }
  }

  nodeMaterial(color: string, opacity: number, emissiveIntensity: number): THREE.MeshLambertMaterial {
    const key = `${color}|${opacity}|${emissiveIntensity}`
    this.usedMaterials.add(key)
    let m = this.materials.get(key)
    if (!m) {
      m = new THREE.MeshLambertMaterial({
        color,
        emissive: color,
        emissiveIntensity,
        transparent: true,
        opacity,
      })
      this.materials.set(key, m)
    }
    return m
  }

  puffMaterial(color: string, opacity: number): THREE.SpriteMaterial {
    const key = `${color}|${opacity}`
    this.usedPuffs.add(key)
    let m = this.puffMaterials.get(key)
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
      this.puffMaterials.set(key, m)
    }
    return m
  }

  glowLinkMaterial(color: string, opacity: number): THREE.MeshBasicMaterial {
    const key = `${color}|${opacity}`
    if (!this.glowMat || this.glowMat.key !== key) {
      this.glowMat?.mat.dispose()
      this.glowMat = {
        key,
        mat: new THREE.MeshBasicMaterial({
          color,
          transparent: true,
          opacity,
        }),
      }
    }
    return this.glowMat.mat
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
    for (const m of this.materials.values()) m.dispose()
    this.materials.clear()
    for (const m of this.puffMaterials.values()) m.dispose()
    this.puffMaterials.clear()
    for (const t of this.labelTextures.values()) t.map.dispose()
    this.labelTextures.clear()
    this.glowMat?.mat.dispose()
    this.glowMat = null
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
    opacity: nodesCfg.opacity_dim,
    emissiveIntensity: nodesCfg.glow_dim,
    scale: nodesCfg.scale_dim,
    puffEvery,
  }
}

export function nodeSize(degree: number, nodesCfg: SettingsValues['graph']['nodes']) {
  return nodesCfg.size_base + Math.sqrt(degree) * nodesCfg.size_per_degree
}

export function puffStride(nodes: Node[], cloudsCfg: SettingsValues['graph']['clouds']) {
  if (!cloudsCfg.enabled || cloudsCfg.max_puffs <= 0) return 0
  const clustered = nodes.filter((n) => n.cluster != null).length
  return Math.max(1, Math.ceil(clustered / cloudsCfg.max_puffs))
}

function updateNodePuff(
  group: THREE.Object3D,
  n: Node,
  s: NodeStyle,
  values: SettingsValues,
  res: NebulaResources,
) {
  const clouds = values.graph.clouds
  const colors = values.graph.colors
  const h = hash(n.id)
  const wantPuff =
    clouds.enabled &&
    clouds.max_puffs > 0 &&
    s.puffEvery > 0 &&
    n.cluster != null &&
    colors.topics.length > 0 &&
    Math.floor(h * 1000) % s.puffEvery === 0

  let sprite: THREE.Sprite | null = null
  for (const child of group.children) {
    if (child.userData.puff) {
      sprite = child as THREE.Sprite
      break
    }
  }

  if (!wantPuff) {
    if (sprite) sprite.visible = false
    return
  }

  const baseOpacity = Math.round(clouds.puff_opacity * (0.7 + 0.6 * h) * 100) / 100
  const mat = res.puffMaterial(topicColor(n.cluster, colors), s.dim ? clouds.puff_opacity_dim : baseOpacity)
  if (!sprite) {
    sprite = new THREE.Sprite(mat)
    sprite.raycast = noRaycast // Wolken dürfen keine Taps abfangen
    sprite.renderOrder = -1
    group.add(sprite)
  } else {
    sprite.material = mat
    sprite.visible = true
  }
  const factor = (0.75 + 0.6 * h) * Math.sqrt(s.puffEvery)
  sprite.userData.puff = factor
  sprite.userData.puffOpacity = baseOpacity
  sprite.scale.setScalar(clouds.puff_size * factor)
}

/** Form je Typ, dazu ein Wolken-Sprite in der Themenfarbe als Kind (bewegt sich mit). */
export function nodeObject(n: Node, s: NodeStyle, values: SettingsValues, res: NebulaResources) {
  const group = new THREE.Group()
  const geom = geometries[resolveShapeName(n.kind, values)] ?? geometries.tetrahedron
  const mesh = new THREE.Mesh(geom, res.nodeMaterial(s.color, s.opacity, s.emissiveIntensity))
  mesh.scale.setScalar(nodeSize(n.degree, values.graph.nodes) * s.scale)
  mesh.userData.nodeMesh = true
  group.add(mesh)
  updateNodePuff(group, n, s, values, res)
  return group
}

/** Passt bestehende Knoten-Meshes, Geometrien und Wolken ohne Neuaufbau der Szene an. */
export function applyNodeStyle(n: Node, s: NodeStyle, values: SettingsValues, res: NebulaResources) {
  const group = n.__threeObj
  if (!group) return
  const targetGeom = geometries[resolveShapeName(n.kind, values)] ?? geometries.tetrahedron
  for (const child of group.children) {
    if (child.userData.nodeMesh) {
      const mesh = child as THREE.Mesh
      if (mesh.geometry !== targetGeom) mesh.geometry = targetGeom
      mesh.material = res.nodeMaterial(s.color, s.opacity, s.emissiveIntensity)
      mesh.scale.setScalar(nodeSize(n.degree, values.graph.nodes) * s.scale)
      break
    }
  }
  updateNodePuff(group, n, s, values, res)
}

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

  update(
    nodes: Node[],
    edges: { src: string; dst: string }[],
    highlighted: Set<string> | null,
    names: Map<number, string> | string[],
    values: SettingsValues,
    res: NebulaResources,
  ) {
    this.clear()
    const { clouds, labels: labelsCfg, colors } = values.graph
    if (colors.topics.length === 0) return

    const sum = new Map<number, { x: number; y: number; z: number; n: number; active: boolean }>()
    const byId = new Map<string, Node>()
    for (const n of nodes) {
      byId.set(n.id, n)
      if (n.cluster == null) continue
      const s = sum.get(n.cluster) ?? { x: 0, y: 0, z: 0, n: 0, active: false }
      s.x += n.x ?? 0
      s.y += n.y ?? 0
      s.z += n.z ?? 0
      s.n++
      if (highlighted?.has(n.id)) s.active = true
      sum.set(n.cluster, s)
    }

    const puffSizeScale = clouds.puff_size / DEFAULT_PUFF_BASE_SIZE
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
      if (clouds.enabled) {
        const puff = Math.max(30, spread * 2.6) * puffSizeScale
        for (const n of nodes) {
          if (n.cluster !== c) continue
          for (const child of n.__threeObj?.children ?? []) {
            if (child.userData.puff) child.scale.setScalar(puff * child.userData.puff)
          }
        }
      }

      if (labelsCfg.enabled) {
        const accent = topicColor(c, colors)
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
        this.labels.push({ sprite, center, spread, baseH, aspect })
      }
    }

    if (!clouds.threads || clouds.thread_opacity <= 0) return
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
      const colorA = topicColor(a, colors)
      const colorB = topicColor(b, colors)
      const op = off
        ? Math.round(clouds.thread_opacity * 0.17 * 100) / 100
        : Math.round(clouds.thread_opacity * strength * 100) / 100
      for (let i = 1; i < steps; i++) {
        const t = i / steps
        const sprite = new THREE.Sprite(res.puffMaterial(t < 0.5 ? colorA : colorB, op))
        sprite.position.lerpVectors(from, to, t)
        sprite.scale.setScalar((30 + 20 * strength) * puffSizeScale)
        sprite.raycast = noRaycast
        sprite.renderOrder = -1
        this.group.add(sprite)
      }
    }
  }

  /** Begrenzt die Bildschirmgröße der Themen-Labels und blendet sie bei Auswahl oder im Inneren einer Wolke aus. */
  updateLabels(
    camera: THREE.Camera,
    viewportHeight: number,
    hasHighlight: boolean,
    labelsCfg: SettingsValues['graph']['labels'],
  ) {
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
      const maxWorldH = (labelsCfg.max_px / viewportHeight) * 2 * depth * tanHalf
      const h = Math.min(item.baseH, maxWorldH)
      item.sprite.scale.set(h * item.aspect, h, 1)
    }
  }
}
