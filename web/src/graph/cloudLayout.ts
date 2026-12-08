// Wolken-Layout für Themen-Cluster (ADR 0015): bestimmt die Ankerpunkte der Themen vor der Knoten-Simulation.
import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, forceZ } from 'd3-force-3d'
import type { SettingsValues } from '../api.ts'

// Geometrische Faktoren für Themen-Ring/Kugel und Wolken-Kollision (Überlappung bzw. Abstand zur Mitte).
export const RING_OVERLAP_FACTOR = 0.75
export const CENTER_CLEARANCE_FACTOR = 1.5

const CLOUD_REPULSION_SCALE = 0.2
const CLOUD_CENTER_GRAVITY = 0.06
const OVERLAP_RELAX_PASSES = 8

export interface CloudLayoutNode {
  id: string
  degree: number
  cluster?: number | null
}

export interface CloudLayoutLink {
  source: string | CloudLayoutNode
  target: string | CloudLayoutNode
  weight: number
}

interface CloudSimNode {
  id: number
  radius: number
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

interface CloudSimLink {
  source: number | CloudSimNode
  target: number | CloudSimNode
  norm: number
}

function cloudRadius(size: number, topics: SettingsValues['graph']['topics']): number {
  return topics.cloud_size_base + topics.cloud_size_per_node * Math.sqrt(size)
}

/**
 * Bisherige feste Anordnung auf Ellipse (bis `ring_max`) bzw. Fibonacci-Kugel.
 * Bei `layout = "ring"` und als Rückfall unter 3 Wolken oder ohne Querverbindungen genutzt.
 */
export function ringAnchors(
  nodes: readonly CloudLayoutNode[],
  center: number | null,
  hasRoot: boolean,
  topics: SettingsValues['graph']['topics'],
): Map<number, [number, number, number]> {
  const size = new Map<number, number>()
  for (const n of nodes) if (n.cluster != null) size.set(n.cluster, (size.get(n.cluster) ?? 0) + 1)
  const hasCenter = center != null && size.has(center)
  // Mitte freihalten: für das Thema des Besitzers oder den Root-Knoten.
  const clear = hasCenter || hasRoot
  const ids = [...size.keys()].filter((id) => !hasCenter || id !== center).sort((a, b) => a - b)
  const k = ids.length
  const radius = Math.max(0, ...[...size.values()].map((s) => cloudRadius(s, topics)))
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
    const sphere =
      Math.max(radius * RING_OVERLAP_FACTOR * Math.sqrt(k), clear ? radius * CENTER_CLEARANCE_FACTOR : 0) * topics.spacing
    const golden = Math.PI * (3 - Math.sqrt(5))
    ids.forEach((id, i) => {
      const y = 1 - (2 * (i + 0.5)) / k
      const r = Math.sqrt(1 - y * y)
      at.set(id, [Math.cos(golden * i) * r * sphere, y * sphere * topics.stretch_y, Math.sin(golden * i) * r * sphere])
    })
  }
  return at
}

function minOriginDistance(radius: number, clear: boolean, hasCenter: boolean, refRadius: number, spacing: number): number {
  if (!clear) return 0
  if (hasCenter) {
    return Math.max((refRadius + radius) * RING_OVERLAP_FACTOR, refRadius * CENTER_CLEARANCE_FACTOR) * spacing
  }
  return refRadius * CENTER_CLEARANCE_FACTOR * spacing
}

function separateOverlaps(
  cloudNodes: CloudSimNode[],
  clear: boolean,
  hasCenter: boolean,
  refRadius: number,
  spacing: number,
): void {
  for (let pass = 0; pass < OVERLAP_RELAX_PASSES; pass++) {
    let moved = false
    for (let i = 0; i < cloudNodes.length; i++) {
      const a = cloudNodes[i]
      if (clear && a.fx == null) {
        const minOrigin = minOriginDistance(a.radius, clear, hasCenter, refRadius, spacing)
        const ax = a.x ?? 0
        const ay = a.y ?? 0
        const az = a.z ?? 0
        const d = Math.hypot(ax, ay, az)
        if (d < minOrigin) {
          if (d > 1e-6) {
            const s = minOrigin / d
            a.x = ax * s
            a.y = ay * s
            a.z = az * s
          } else {
            a.x = minOrigin
            a.y = 0
            a.z = 0
          }
          moved = true
        }
      }
      for (let j = i + 1; j < cloudNodes.length; j++) {
        const b = cloudNodes[j]
        const minD = (a.radius + b.radius) * RING_OVERLAP_FACTOR * spacing
        const dx = (b.x ?? 0) - (a.x ?? 0)
        const dy = (b.y ?? 0) - (a.y ?? 0)
        const dz = (b.z ?? 0) - (a.z ?? 0)
        const d = Math.hypot(dx, dy, dz)
        if (d < minD) {
          const nx = d > 1e-6 ? dx / d : 1
          const ny = d > 1e-6 ? dy / d : 0
          const nz = d > 1e-6 ? dz / d : 0
          const delta = minD - d
          if (a.fx != null) {
            b.x = (b.x ?? 0) + nx * delta
            b.y = (b.y ?? 0) + ny * delta
            b.z = (b.z ?? 0) + nz * delta
          } else if (b.fx != null) {
            a.x = (a.x ?? 0) - nx * delta
            a.y = (a.y ?? 0) - ny * delta
            a.z = (a.z ?? 0) - nz * delta
          } else {
            a.x = (a.x ?? 0) - nx * delta * 0.5
            a.y = (a.y ?? 0) - ny * delta * 0.5
            a.z = (a.z ?? 0) - nz * delta * 0.5
            b.x = (b.x ?? 0) + nx * delta * 0.5
            b.y = (b.y ?? 0) + ny * delta * 0.5
            b.z = (b.z ?? 0) + nz * delta * 0.5
          }
          moved = true
        }
      }
    }
    if (!moved) break
  }
}

/**
 * Berechnet Ankerpunkte je Themen-ID (`cluster`).
 * Im Modus `connections` ziehen sich verbundene Wolken anhand normierter Kantengewichte an
 * und stoßen unverbundene ab; unter 3 Wolken oder ohne Querverbindungen greift der Ring.
 */
export function cloudLayout(
  nodes: readonly CloudLayoutNode[],
  links: readonly CloudLayoutLink[],
  center: number | null,
  hasRoot: boolean,
  topics: SettingsValues['graph']['topics'],
): Map<number, [number, number, number]> {
  if (topics.layout === 'ring') {
    return ringAnchors(nodes, center, hasRoot, topics)
  }

  const size = new Map<number, number>()
  const byId = new Map<string, CloudLayoutNode>()
  for (const n of nodes) {
    byId.set(n.id, n)
    if (n.cluster != null) size.set(n.cluster, (size.get(n.cluster) ?? 0) + 1)
  }
  if (size.size < 3) {
    return ringAnchors(nodes, center, hasRoot, topics)
  }

  const pairRaw = new Map<string, { a: number; b: number; raw: number }>()
  for (const l of links) {
    const a = typeof l.source === 'string' ? byId.get(l.source) : l.source
    const b = typeof l.target === 'string' ? byId.get(l.target) : l.target
    if (!a || !b || a.cluster == null || b.cluster == null || a.cluster === b.cluster) continue
    const w = Number.isFinite(l.weight) && l.weight > 0 ? l.weight : 0
    if (w <= 0) continue
    const lo = Math.min(a.cluster, b.cluster)
    const hi = Math.max(a.cluster, b.cluster)
    const key = `${lo}:${hi}`
    const entry = pairRaw.get(key)
    if (entry) entry.raw += w
    else pairRaw.set(key, { a: lo, b: hi, raw: w })
  }

  if (pairRaw.size === 0) {
    return ringAnchors(nodes, center, hasRoot, topics)
  }

  const hasCenter = center != null && size.has(center)
  const clear = hasCenter || hasRoot
  const nonCenterIds = [...size.keys()].filter((id) => !hasCenter || id !== center).sort((a, b) => a - b)
  const maxRadius = Math.max(0, ...[...size.values()].map((s) => cloudRadius(s, topics)))
  const refRadius = hasCenter ? cloudRadius(size.get(center)!, topics) : maxRadius

  const cloudNodes: CloudSimNode[] = []
  if (hasCenter) {
    cloudNodes.push({ id: center, radius: refRadius, x: 0, y: 0, z: 0, fx: 0, fy: 0, fz: 0 })
  }

  const startSphere =
    Math.max(
      maxRadius * RING_OVERLAP_FACTOR * Math.sqrt(Math.max(nonCenterIds.length, 1)),
      clear ? maxRadius * CENTER_CLEARANCE_FACTOR : 0,
    ) * topics.spacing
  const golden = Math.PI * (3 - Math.sqrt(5))
  nonCenterIds.forEach((id, i) => {
    const y = 1 - (2 * (i + 0.5)) / nonCenterIds.length
    const r = Math.sqrt(Math.max(0, 1 - y * y))
    cloudNodes.push({
      id,
      radius: cloudRadius(size.get(id)!, topics),
      x: Math.cos(golden * i) * r * startSphere,
      y: y * startSphere,
      z: Math.sin(golden * i) * r * startSphere,
    })
  })

  const cloudLinks: CloudSimLink[] = [...pairRaw.values()]
    .sort((p, q) => p.a - q.a || p.b - q.b)
    .map(({ a, b, raw }) => ({
      source: a,
      target: b,
      norm: raw / Math.sqrt(size.get(a)! * size.get(b)!),
    }))

  const iterations = Math.max(1, Math.round(topics.iterations))
  const clearanceForce = () => {
    if (!clear) return
    for (const c of cloudNodes) {
      if (c.fx != null) continue
      const minD = minOriginDistance(c.radius, clear, hasCenter, refRadius, topics.spacing)
      const x = (c.x ?? 0) + (c.vx ?? 0)
      const y = (c.y ?? 0) + (c.vy ?? 0)
      const z = (c.z ?? 0) + (c.vz ?? 0)
      const d = Math.hypot(x, y, z)
      if (d < minD) {
        if (d > 1e-6) {
          const push = (minD - d) / d
          c.vx = (c.vx ?? 0) + x * push
          c.vy = (c.vy ?? 0) + y * push
          c.vz = (c.vz ?? 0) + z * push
        } else {
          c.vx = (c.vx ?? 0) + minD
        }
      }
    }
  }

  const sim = forceSimulation<CloudSimNode>(cloudNodes, 3)
    .force(
      'charge',
      forceManyBody<CloudSimNode>().strength(
        (c) => -CLOUD_REPULSION_SCALE * topics.repulsion * (c.radius * topics.spacing) ** 2,
      ),
    )
    .force(
      'link',
      forceLink<CloudSimNode, CloudSimLink>(cloudLinks)
        .id((c) => c.id)
        .distance((l) => ((l.source as CloudSimNode).radius + (l.target as CloudSimNode).radius) * topics.spacing)
        .strength((l) => Math.min(1, l.norm * topics.attraction)),
    )
    .force('x', forceX<CloudSimNode>(0).strength(CLOUD_CENTER_GRAVITY))
    .force('y', forceY<CloudSimNode>(0).strength(CLOUD_CENTER_GRAVITY))
    .force('z', forceZ<CloudSimNode>(0).strength(CLOUD_CENTER_GRAVITY))
    .force('collide', forceCollide<CloudSimNode>((c) => c.radius * RING_OVERLAP_FACTOR * topics.spacing).iterations(3))
    .force('clearance', clearanceForce)
    .stop()

  sim.alphaDecay(1 - Math.pow(sim.alphaMin(), 1 / iterations))
  for (let i = 0; i < iterations; i++) sim.tick()

  for (const c of cloudNodes) {
    if (c.fx == null) {
      c.x = (c.x ?? 0) * topics.stretch_x
      c.y = (c.y ?? 0) * topics.stretch_y
    }
  }

  separateOverlaps(cloudNodes, clear, hasCenter, refRadius, topics.spacing)

  const at = new Map<number, [number, number, number]>()
  for (const c of cloudNodes) {
    at.set(c.id, [c.x ?? 0, c.y ?? 0, c.z ?? 0])
  }
  return at
}
