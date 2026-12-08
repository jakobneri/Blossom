// Force-Layout im Web Worker (Spec §14, ADR 0012), damit die Seite bei 5.000 Knoten flüssig bleibt.
// Schickt Zwischenstände, damit der Graph sofort sichtbar ist und sich dann setzt.
import { forceCenter, forceLink, forceManyBody, forceSimulation, forceX, forceY, forceZ } from 'd3-force-3d'
import type { SettingsValues } from '../api.ts'

// Technisches Sende-Intervall (~10 fps) für Zwischenstände an den Hauptthread.
const WORKER_PROGRESS_MS = 100
// Geometrische Faktoren für Themen-Ring/Kugel (Überlappung bzw. Abstand zur Mitte).
const RING_OVERLAP_FACTOR = 0.75
const CENTER_CLEARANCE_FACTOR = 1.5

export interface LayoutRequest {
  nodes: { id: string; degree: number; cluster?: number | null; x?: number; y?: number; z?: number }[]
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
  const anchor = anchors(nodes, e.data.center ?? null, root != null, topics)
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
      if (n.cluster == null) continue
      const s = c.get(n.cluster) ?? [0, 0, 0, 0]
      s[0] += n.x ?? 0
      s[1] += n.y ?? 0
      s[2] += n.z ?? 0
      s[3]++
      c.set(n.cluster, s)
    }
    const k = strength * alpha
    for (const n of nodes) {
      const s = n.cluster == null ? undefined : c.get(n.cluster)
      if (!s || s[3] < 2) continue
      n.vx = (n.vx ?? 0) + (s[0] / s[3] - (n.x ?? 0)) * k
      n.vy = (n.vy ?? 0) + (s[1] / s[3] - (n.y ?? 0)) * k
      n.vz = (n.vz ?? 0) + (s[2] / s[3] - (n.z ?? 0)) * k
    }
  }
}

/**
 * Ankerpunkte der Themen: auf einer Ellipse (hochkant, fürs Handy), bei vielen
 * Themen auf einer Kugel. Abstand so, dass sich die Wolken nur am Rand berühren.
 */
function anchors(
  nodes: SimNode[],
  center: number | null,
  hasRoot: boolean,
  topics: SettingsValues['graph']['topics'],
) {
  const size = new Map<number, number>()
  for (const n of nodes) if (n.cluster != null) size.set(n.cluster, (size.get(n.cluster) ?? 0) + 1)
  const hasCenter = center != null && size.has(center)
  // Mitte freihalten: für das Thema des Besitzers oder den Root-Knoten.
  const clear = hasCenter || hasRoot
  const ids = [...size.keys()].filter((id) => !hasCenter || id !== center).sort((a, b) => a - b)
  const k = ids.length
  const radius = Math.max(0, ...[...size.values()].map((s) => topics.cloud_size_base + topics.cloud_size_per_node * Math.sqrt(s)))
  const at = new Map<number, [number, number, number]>()
  if (hasCenter) at.set(center, [0, 0, 0])
  if (k === 1 && !clear) at.set(ids[0], [0, 0, 0])
  else if (k <= topics.ring_max) {
    // Mit Mitte: Ring so weit, dass er die Wolke in der Mitte freilässt.
    const ring =
      Math.max(
        (radius * RING_OVERLAP_FACTOR) / Math.sin(Math.PI / Math.max(k, 2)),
        clear ? radius * CENTER_CLEARANCE_FACTOR : 0,
      ) * topics.spacing
    ids.forEach((id, i) => {
      const a = Math.PI / 2 + (2 * Math.PI * i) / k
      at.set(id, [Math.cos(a) * ring * topics.stretch_x, Math.sin(a) * ring * topics.stretch_y, 0])
    })
  } else {
    // Fibonacci-Kugel: gleichmäßig verteilt; Fläche je Thema ~ (0,75 r)².
    const sphere = Math.max(radius * RING_OVERLAP_FACTOR * Math.sqrt(k), clear ? radius * CENTER_CLEARANCE_FACTOR : 0) * topics.spacing
    const golden = Math.PI * (3 - Math.sqrt(5))
    ids.forEach((id, i) => {
      const y = 1 - (2 * (i + 0.5)) / k
      const r = Math.sqrt(1 - y * y)
      at.set(id, [Math.cos(golden * i) * r * sphere, y * sphere * topics.stretch_y, Math.sin(golden * i) * r * sphere])
    })
  }
  const origin: [number, number, number] = [0, 0, 0]
  return (n: SimNode) => (n.cluster != null ? (at.get(n.cluster) ?? origin) : origin)
}
