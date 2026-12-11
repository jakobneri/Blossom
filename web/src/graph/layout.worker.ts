// Force-Layout im Web Worker (Spec §14, ADR 0012), damit die Seite bei 5.000 Knoten flüssig bleibt.
// Schickt Zwischenstände, damit der Graph sofort sichtbar ist und sich dann setzt.
import { forceCenter, forceLink, forceManyBody, forceSimulation, forceX, forceY, forceZ } from 'd3-force-3d'
import type { SettingsValues } from '../api.ts'
import { cloudLayout } from './cloudLayout.ts'

// Technisches Sende-Intervall (~10 fps) für Zwischenstände an den Hauptthread.
const WORKER_PROGRESS_MS = 100

export interface LayoutRequest {
  nodes: { id: string; degree: number; cluster?: number | null; sub?: number | null; x?: number; y?: number; z?: number }[]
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
  cluster?: number | null
  /** Tiefstes Unterthema: Knoten sammeln sich darum innerhalb der Oberthema-Wolke. */
  sub?: number | null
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
  // Unterthemen bekommen eigene Ankerpunkte auf einer Kugel innerhalb der Oberthema-Wolke
  // (Fibonacci-Verteilung), damit sich ihre Knoten nicht vermischen.
  const subCount = new Map<number, Map<number, number>>()
  for (const n of nodes) {
    if (n.cluster == null || n.sub == null || n.sub === n.cluster) continue
    const m = subCount.get(n.cluster) ?? new Map<number, number>()
    m.set(n.sub, (m.get(n.sub) ?? 0) + 1)
    subCount.set(n.cluster, m)
  }
  const clusterSize = new Map<number, number>()
  for (const n of nodes) if (n.cluster != null) clusterSize.set(n.cluster, (clusterSize.get(n.cluster) ?? 0) + 1)
  const subAnchor = new Map<number, [number, number, number]>()
  for (const [c, subs] of subCount) {
    const base = anchorMap.get(c) ?? origin
    const radius = (topics.cloud_size_base + topics.cloud_size_per_node * Math.sqrt(clusterSize.get(c) ?? 1)) * 0.75
    const ids = [...subs.keys()].sort((a, b) => a - b)
    const k = ids.length
    ids.forEach((id, i) => {
      const y = k === 1 ? 0 : 1 - (2 * i) / (k - 1)
      const r = Math.sqrt(Math.max(0, 1 - y * y))
      const phi = i * Math.PI * (3 - Math.sqrt(5))
      subAnchor.set(id, [
        base[0] + Math.cos(phi) * r * radius,
        base[1] + y * radius,
        base[2] + Math.sin(phi) * r * radius,
      ])
    })
  }
  const anchor = (n: SimNode) => {
    if (n.sub != null && n.sub !== n.cluster) {
      const a = subAnchor.get(n.sub)
      if (a) return a
    }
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
  const pull = (n: SimNode) => (n.cluster != null ? physics.gravity : physics.gravity_unclustered)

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
    .force('cluster', clusterForce(nodes, physics.cluster_cohesion))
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
function clusterForce(nodes: SimNode[], strength: number) {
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
    const k = strength * alpha
    for (const n of nodes) {
      const key = n.sub ?? n.cluster
      const s = key == null ? undefined : c.get(key)
      if (!s || s[3] < 2) continue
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
