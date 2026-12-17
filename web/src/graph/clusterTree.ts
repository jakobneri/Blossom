// Themen-Baum aus den Clustern der Graph-Antwort: Oberthemen, Unterthemen und die
// Knoten je Thema. Gemeinsame Grundlage für Garten und Karte.
import type { Graph, GraphNode } from '../api.ts'

export const UNASSIGNED = -1

export interface ClusterTree {
  rootNode: GraphNode | null
  /** Thema je Knoten (UNASSIGNED, wenn keins passt); der Root-Knoten fehlt. */
  clusterOf: Map<string, number>
  own: Map<number, GraphNode[]>
  kids: Map<number, number[]>
  total: Map<number, number>
  /** Oberthemen mit Inhalt, größte zuerst. */
  tops: number[]
  labelOf: (cid: number) => string
  hueOf: (cid: number) => number
}

function hash(s: string): number {
  let h = 2166136261
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i)
    h = Math.imul(h, 16777619)
  }
  return h >>> 0
}

export function buildClusterTree(
  nodes: GraphNode[],
  clusters: Graph['clusters'],
  root: string | null,
  unassignedLabel: string,
): ClusterTree {
  const cl = new Map(clusters.map((c) => [c.id, c]))
  const rootNode = root ? (nodes.find((n) => n.id === root) ?? null) : null
  const clusterOf = new Map<string, number>()
  const own = new Map<number, GraphNode[]>()
  for (const n of nodes) {
    if (n.id === rootNode?.id) continue
    const raw = n.topic_path?.length ? n.topic_path[n.topic_path.length - 1] : n.cluster
    let cid = raw != null && cl.has(raw) ? raw : n.cluster != null && cl.has(n.cluster) ? n.cluster : UNASSIGNED
    if (cid !== UNASSIGNED && cl.get(cid)?.center) cid = UNASSIGNED
    clusterOf.set(n.id, cid)
    const list = own.get(cid) ?? []
    list.push(n)
    own.set(cid, list)
  }
  const kids = new Map<number, number[]>()
  const tops: number[] = []
  for (const c of clusters) {
    if (c.center) continue
    if (c.parent != null && cl.has(c.parent) && !cl.get(c.parent)?.center) {
      const l = kids.get(c.parent) ?? []
      l.push(c.id)
      kids.set(c.parent, l)
    } else tops.push(c.id)
  }
  if ((own.get(UNASSIGNED)?.length ?? 0) > 0) tops.push(UNASSIGNED)
  const total = new Map<number, number>()
  const sizeOf = (cid: number): number => {
    const v = (own.get(cid)?.length ?? 0) + (kids.get(cid) ?? []).reduce((s, k) => s + sizeOf(k), 0)
    total.set(cid, v)
    return v
  }
  tops.forEach(sizeOf)
  const planted = tops.filter((c) => (total.get(c) ?? 0) > 0).sort((a, b) => (total.get(b) ?? 0) - (total.get(a) ?? 0))
  return {
    rootNode,
    clusterOf,
    own,
    kids,
    total,
    tops: planted,
    labelOf: (cid) => (cid === UNASSIGNED ? unassignedLabel : (cl.get(cid)?.label ?? '')),
    hueOf: (cid) => (cid === UNASSIGNED ? 220 : hash('h' + cid) % 360),
  }
}
