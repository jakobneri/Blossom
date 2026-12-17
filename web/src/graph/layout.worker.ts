// Force-Layout im Web Worker (Spec §14, ADR 0012), damit die Seite bei 5.000 Knoten flüssig bleibt.
// Schickt Zwischenstände, damit der Graph sofort sichtbar ist und sich dann setzt.
import { forceCenter, forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, forceZ } from 'd3-force-3d'
import type { SettingsValues } from '../api.ts'
import { cloudLayout } from './cloudLayout.ts'

// Technisches Sende-Intervall (~10 fps) für Zwischenstände an den Hauptthread.
const WORKER_PROGRESS_MS = 100
// Ab dieser Knotenzahl gliedert sich eine Wolke ohne Unterthemen nach Knotenart.
const KIND_SPLIT_MIN_NODES = 12
// Radius der Art-Inseln relativ zum Wolkenradius.
const KIND_SPLIT_RADIUS = 0.55
// Wolkengröße, ab der die Schwerkraft zum Anker halbiert wird.
const CLOUD_AIRY_NODES = 40
// Kollisionsradius eines Knotens: Basis plus Anteil je √Grad.
const COLLIDE_BASE = 4
const COLLIDE_PER_DEGREE = 1.2
const COLLIDE_MAX = 9
// Unterthemen sitzen weiter auseinander (Radius relativ zur Wolke, oberste bzw. tiefere Ebene).
const SUB_RADIUS_TOP = 1.0
const SUB_RADIUS_DEEP = 0.7

export interface LayoutRequest {
  nodes: { id: string; degree: number; kind?: string; cluster?: number | null; sub?: number | null; path?: number[]; x?: number; y?: number; z?: number }[]
  links: { source: string; target: string; weight: number }[]
  /** Thema des Besitzers: liegt in der Mitte, die übrigen Themen im Ring darum. */
  center?: number | null
  /** Root-Knoten: fest im Ursprung, die Themen halten Abstand (ADR 0014). */
  root?: string | null
  physics: SettingsValues['graph']['physics']
  topics: SettingsValues['graph']['topics']
}

export interface LayoutUpdate {
  positions: Float32Array // x,y,z je Knoten in Eingabereihenfolge
  done: boolean
}

type SimNode = {
  id: string
  degree: number
  /** Knotenart: gliedert große Wolken ohne Unterthemen in Gruppen. */
  kind?: string
  cluster?: number | null
  /** Tiefstes Unterthema: Knoten sammeln sich darum innerhalb der Oberthema-Wolke. */
  sub?: number | null
  /** Themen-Pfad von oben nach unten (nur bei Unterthemen). */
  path?: number[]
  x?: number
  y?: number
  z?: number
  vx?: number
  vy?: number
  vz?: number
  fx?: number
  fy?: number
  fz?: number
}
type SimLink = { source: string | SimNode; target: string | SimNode; weight: number }

self.onmessage = (e: MessageEvent<LayoutRequest>) => {
  const { physics, topics } = e.data
  const nodes: SimNode[] = e.data.nodes.map((n) => ({ ...n }))
  const links = e.data.links.map((l) => ({ ...l }))
  const byId = new Map(nodes.map((n) => [n.id, n]))
  const root = e.data.root != null ? byId.get(e.data.root) : undefined
  if (root) {
    root.x = root.fx = 0
    root.y = root.fy = 0
    root.z = root.fz = 0
  }
  const anchorMap = cloudLayout(nodes, links, e.data.center ?? null, root != null, topics)
  const origin: [number, number, number] = [0, 0, 0]
  // Unterthemen bekommen eigene Ankerpunkte auf einer Kugel innerhalb ihres direkten Oberthemas
  // (Fibonacci-Verteilung, rekursiv über den Themen-Pfad), damit sich Knoten nicht vermischen.
  const members = new Map<number, number>()
  const kids = new Map<number, Set<number>>()
  for (const n of nodes) {
    const path = n.path ?? (n.cluster != null ? [n.cluster] : [])
    for (let k = 0; k < path.length; k++) {
      members.set(path[k], (members.get(path[k]) ?? 0) + 1)
      if (k > 0) {
        const set = kids.get(path[k - 1]) ?? new Set<number>()
        set.add(path[k])
        kids.set(path[k - 1], set)
      }
    }
  }
  const topicAnchor = new Map<number, [number, number, number]>()
  const place = (id: number, at: [number, number, number], level: number) => {
    topicAnchor.set(id, at)
    const sub = [...(kids.get(id) ?? [])].sort((a, b) => a - b)
    if (sub.length === 0) return
    const radius =
      (topics.cloud_size_base + topics.cloud_size_per_node * Math.sqrt(members.get(id) ?? 1)) *
      (level === 0 ? SUB_RADIUS_TOP : SUB_RADIUS_DEEP)
    sub.forEach((child, i) => {
      const y = sub.length === 1 ? 0 : 1 - (2 * i) / (sub.length - 1)
      const r = Math.sqrt(Math.max(0, 1 - y * y))
      const phi = i * Math.PI * (3 - Math.sqrt(5))
      place(child, [at[0] + Math.cos(phi) * r * radius, at[1] + y * radius, at[2] + Math.sin(phi) * r * radius], level + 1)
    })
  }
  for (const root of new Set(nodes.flatMap((n) => (n.path?.length ? [n.path[0]] : [])))) {
    place(root, anchorMap.get(root) ?? origin, 0)
  }
  // Große Wolken ohne Unterthemen gliedern sich nach Knotenart: jede Art bekommt eine eigene
  // Insel (Fibonacci-Kugel) innerhalb der Wolke, damit Kugeln, Diamanten und Pyramiden nicht ineinanderliegen.
  const kindAnchor = new Map<string, [number, number, number]>()
  const kindsByCluster = new Map<number, string[]>()
  for (const n of nodes) {
    if (n.cluster == null || !n.kind || (n.sub != null && n.sub !== n.cluster)) continue
    const list = kindsByCluster.get(n.cluster) ?? []
    if (!list.includes(n.kind)) list.push(n.kind)
    kindsByCluster.set(n.cluster, list)
  }
  for (const [cluster, kinds] of kindsByCluster) {
    const size = members.get(cluster) ?? 0
    if (kinds.length < 2 || size < KIND_SPLIT_MIN_NODES) continue
    const base = anchorMap.get(cluster) ?? origin
    const radius = (topics.cloud_size_base + topics.cloud_size_per_node * Math.sqrt(size)) * KIND_SPLIT_RADIUS
    kinds.sort().forEach((kind, i) => {
      const y = kinds.length === 1 ? 0 : 1 - (2 * i) / (kinds.length - 1)
      const r = Math.sqrt(Math.max(0, 1 - y * y))
      const phi = i * Math.PI * (3 - Math.sqrt(5))
      kindAnchor.set(`${cluster}:${kind}`, [
        base[0] + Math.cos(phi) * r * radius,
        base[1] + y * radius,
        base[2] + Math.sin(phi) * r * radius,
      ])
    })
  }
  const anchor = (n: SimNode) => {
    if (n.sub != null && n.sub !== n.cluster) {
      const a = topicAnchor.get(n.sub)
      if (a) return a
    }
    const k = n.cluster != null && n.kind ? kindAnchor.get(`${n.cluster}:${n.kind}`) : undefined
    if (k) return k
    return n.cluster != null ? (anchorMap.get(n.cluster) ?? origin) : origin
  }
  // Kanten zwischen Themen und zum Root-Knoten ziehen kaum, sonst kleben die Wolken
  // aneinander bzw. am Root in der Mitte.
  const cross = (l: SimLink) => {
    const a = typeof l.source === 'string' ? byId.get(l.source) : l.source
    const b = typeof l.target === 'string' ? byId.get(l.target) : l.target
    if (root && root.cluster == null && (a === root || b === root)) return true
    return a?.cluster != null && b?.cluster != null && a.cluster !== b.cluster
  }
  // Große Wolken bekommen schwächere Schwerkraft, damit sie sich luftig ausbreiten.
  const pull = (n: SimNode) =>
    n.cluster != null ? physics.gravity / (1 + (members.get(n.cluster) ?? 0) / CLOUD_AIRY_NODES) : physics.gravity_unclustered

  const sim = forceSimulation<SimNode>(nodes, 3)
    .velocityDecay(physics.damping)
    .force(
      'link',
      forceLink<SimNode, SimLink>(links)
        .id((d) => d.id)
        .distance((l) =>
          cross(l)
            ? physics.cross_link_distance
            : physics.link_distance + physics.link_distance_weak * (1 - Math.min(1, l.weight)),
        )
        .strength((l) =>
          cross(l)
            ? physics.cross_link_elasticity
            : physics.elasticity + physics.elasticity_weight * Math.min(1, l.weight),
        ),
    )
    .force(
      'charge',
      forceManyBody()
        .strength(-physics.repulsion)
        .theta(physics.repulsion_theta)
        .distanceMax(physics.repulsion_max_distance),
    )
    // Jedes Thema hat einen eigenen Ankerpunkt, Knoten ohne Thema die Mitte.
    .force('x', forceX<SimNode>((n) => anchor(n)[0]).strength(pull))
    .force('y', forceY<SimNode>((n) => anchor(n)[1]).strength(pull))
    .force('z', forceZ<SimNode>((n) => anchor(n)[2]).strength(pull))
    // Themen zusammenhalten, damit die Wolken als eigene Bereiche sichtbar werden.
    .force('cluster', clusterForce(nodes, physics.cluster_cohesion, members))
    // Knoten dürfen sich nicht überlagern (Radius grob an Knotengröße und Grad orientiert).
    .force('collide', forceCollide<SimNode>((n) => Math.min(COLLIDE_MAX, COLLIDE_BASE + COLLIDE_PER_DEGREE * Math.sqrt(n.degree))).strength(0.8).iterations(1))
    // Unterthemen enger zusammenziehen als die Oberthema-Wolke (klar getrennte Gruppen).
    .force('sub', subForce(nodes, physics.cluster_cohesion * 3))
    .stop()

  // Mit Root-Knoten ist der Ursprung schon fest; Zentrieren würde alles gegen ihn verschieben.
  if (physics.center && !root) {
    sim.force('center', forceCenter())
  }
  sim.alphaDecay(nodes.length > physics.large_graph_nodes ? physics.cooling_large : physics.cooling)

  const ticks = Math.ceil(Math.log(sim.alphaMin()) / Math.log(1 - sim.alphaDecay()))
  const post = (done: boolean) => {
    const positions = new Float32Array(nodes.length * 3)
    nodes.forEach((n, i) => {
      positions[i * 3] = n.x ?? 0
      positions[i * 3 + 1] = n.y ?? 0
      positions[i * 3 + 2] = n.z ?? 0
    })
    ;(self as unknown as Worker).postMessage({ positions, done } satisfies LayoutUpdate, [positions.buffer])
  }
  let last = performance.now()
  for (let i = 0; i < ticks; i++) {
    sim.tick()
    if (performance.now() - last > WORKER_PROGRESS_MS) {
      post(false)
      last = performance.now()
    }
  }
  post(true)
}

/** Zieht jeden Knoten leicht zum Schwerpunkt seines Themas. */
function clusterForce(nodes: SimNode[], strength: number, members: Map<number, number>) {
  return (alpha: number) => {
    const c = new Map<number, [number, number, number, number]>()
    for (const n of nodes) {
      const key = n.sub ?? n.cluster
      if (key == null) continue
      const s = c.get(key) ?? [0, 0, 0, 0]
      s[0] += n.x ?? 0
      s[1] += n.y ?? 0
      s[2] += n.z ?? 0
      s[3]++
      c.set(key, s)
    }
    for (const n of nodes) {
      const key = n.sub ?? n.cluster
      const s = key == null ? undefined : c.get(key)
      if (!s || s[3] < 2) continue
      const k = (strength * alpha) / (1 + (members.get(n.cluster ?? key!) ?? 0) / CLOUD_AIRY_NODES)
      n.vx = (n.vx ?? 0) + (s[0] / s[3] - (n.x ?? 0)) * k
      n.vy = (n.vy ?? 0) + (s[1] / s[3] - (n.y ?? 0)) * k
      n.vz = (n.vz ?? 0) + (s[2] / s[3] - (n.z ?? 0)) * k
    }
  }
}

/** Zieht Knoten eines Unterthemas zusätzlich zu dessen Schwerpunkt. */
function subForce(nodes: SimNode[], strength: number) {
  return (alpha: number) => {
    const c = new Map<number, [number, number, number, number]>()
    for (const n of nodes) {
      if (n.sub == null || n.sub === n.cluster) continue
      const s = c.get(n.sub) ?? [0, 0, 0, 0]
      s[0] += n.x ?? 0
      s[1] += n.y ?? 0
      s[2] += n.z ?? 0
      s[3]++
      c.set(n.sub, s)
    }
    const k = strength * alpha
    for (const n of nodes) {
      const s = n.sub == null || n.sub === n.cluster ? undefined : c.get(n.sub)
      if (!s || s[3] < 2) continue
      n.vx = (n.vx ?? 0) + (s[0] / s[3] - (n.x ?? 0)) * k
      n.vy = (n.vy ?? 0) + (s[1] / s[3] - (n.y ?? 0)) * k
      n.vz = (n.vz ?? 0) + (s[2] / s[3] - (n.z ?? 0)) * k
    }
  }
}
