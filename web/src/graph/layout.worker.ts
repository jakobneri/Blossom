// Force-Layout im Web Worker (Spec §14), damit die Seite bei 5.000 Knoten flüssig bleibt.
// Schickt Zwischenstände, damit der Graph sofort sichtbar ist und sich dann setzt.
import { forceCenter, forceLink, forceManyBody, forceSimulation, forceX, forceY, forceZ } from 'd3-force-3d'

export interface LayoutRequest {
  nodes: { id: string; degree: number; cluster?: number | null }[]
  links: { source: string; target: string; weight: number }[]
  /** Thema des Besitzers: liegt in der Mitte, die übrigen Themen im Ring darum. */
  center?: number | null
}

export interface LayoutUpdate {
  positions: Float32Array // x,y,z je Knoten in Eingabereihenfolge
  done: boolean
}

type SimNode = { id: string; degree: number; cluster?: number | null; x?: number; y?: number; z?: number; vx?: number; vy?: number; vz?: number }
type SimLink = { source: string | SimNode; target: string | SimNode; weight: number }

self.onmessage = (e: MessageEvent<LayoutRequest>) => {
  const nodes: SimNode[] = e.data.nodes.map((n) => ({ ...n }))
  const links = e.data.links.map((l) => ({ ...l }))
  const anchor = anchors(nodes, e.data.center ?? null)
  const byId = new Map(nodes.map((n) => [n.id, n]))
  // Kanten zwischen Themen ziehen kaum, sonst kleben die Wolken aneinander.
  const cross = (l: SimLink) => {
    const a = typeof l.source === 'string' ? byId.get(l.source) : l.source
    const b = typeof l.target === 'string' ? byId.get(l.target) : l.target
    return a?.cluster != null && b?.cluster != null && a.cluster !== b.cluster
  }
  const sim = forceSimulation<SimNode>(nodes, 3)
    .force(
      'link',
      forceLink<SimNode, SimLink>(links)
        .id((d) => d.id)
        .distance((l) => (cross(l) ? 120 : 20 + 30 * (1 - Math.min(1, l.weight))))
        .strength((l) => (cross(l) ? 0.01 : 0.3 + 0.5 * Math.min(1, l.weight))),
    )
    .force('charge', forceManyBody().strength(-25).theta(1.2).distanceMax(400))
    .force('center', forceCenter())
    // Jedes Thema hat einen eigenen Ankerpunkt, Knoten ohne Thema die Mitte
    // (leichte Schwerkraft, damit sie nicht davontreiben).
    .force('x', forceX<SimNode>((n) => anchor(n)[0]).strength(pull))
    .force('y', forceY<SimNode>((n) => anchor(n)[1]).strength(pull))
    .force('z', forceZ<SimNode>((n) => anchor(n)[2]).strength(pull))
    // Themen zusammenhalten, damit die Wolken als eigene Bereiche sichtbar werden.
    .force('cluster', clusterForce(nodes, 0.1))
    .stop()
  // Große Graphen: weniger Schritte (gut 100 statt 300), das Layout bleibt brauchbar.
  if (nodes.length > 2000) sim.alphaDecay(0.05)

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
    // Etwa 10 Bilder pro Sekunde an die Seite schicken.
    if (performance.now() - last > 100) {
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

const pull = (n: SimNode) => (n.cluster != null ? 0.06 : 0.03)

/**
 * Ankerpunkte der Themen: auf einer Ellipse (hochkant, fürs Handy), bei vielen
 * Themen auf einer Kugel. Abstand so, dass sich die Wolken nur am Rand berühren.
 */
function anchors(nodes: SimNode[], center: number | null) {
  const size = new Map<number, number>()
  for (const n of nodes) if (n.cluster != null) size.set(n.cluster, (size.get(n.cluster) ?? 0) + 1)
  const hasCenter = center != null && size.has(center)
  const ids = [...size.keys()].filter((id) => !hasCenter || id !== center).sort((a, b) => a - b)
  const k = ids.length
  const radius = Math.max(0, ...[...size.values()].map((s) => 15 + 10 * Math.sqrt(s)))
  const at = new Map<number, [number, number, number]>()
  if (hasCenter) at.set(center, [0, 0, 0])
  if (k === 1 && !hasCenter) at.set(ids[0], [0, 0, 0])
  else if (k <= 6) {
    // Mit Mitte: Ring so weit, dass er die Wolke in der Mitte freilässt.
    const ring = Math.max((radius * 0.75) / Math.sin(Math.PI / Math.max(k, 2)), hasCenter ? radius * 1.5 : 0)
    ids.forEach((id, i) => {
      const a = Math.PI / 2 + (2 * Math.PI * i) / k
      at.set(id, [Math.cos(a) * ring * 0.8, Math.sin(a) * ring * 1.25, 0])
    })
  } else {
    // Fibonacci-Kugel: gleichmäßig verteilt; Fläche je Thema ~ (0,75 r)².
    const sphere = Math.max(radius * 0.75 * Math.sqrt(k), hasCenter ? radius * 1.5 : 0)
    const golden = Math.PI * (3 - Math.sqrt(5))
    ids.forEach((id, i) => {
      const y = 1 - (2 * (i + 0.5)) / k
      const r = Math.sqrt(1 - y * y)
      at.set(id, [Math.cos(golden * i) * r * sphere, y * sphere * 1.25, Math.sin(golden * i) * r * sphere])
    })
  }
  const origin: [number, number, number] = [0, 0, 0]
  return (n: SimNode) => (n.cluster != null ? (at.get(n.cluster) ?? origin) : origin)
}
