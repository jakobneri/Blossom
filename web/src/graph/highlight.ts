// Was hängt mit einem angetippten Knoten zusammen? Direkte Nachbarn immer, dazu
// Nachbarn der Nachbarn, aber nur über aussagekräftige Wege: nicht über Hubs
// (z. B. eine Entität, die überall vorkommt) und nicht über schwache `similar`-Kanten.

export interface HighlightEdge {
  src: string
  dst: string
  relation: string
  weight: number
}

/** Ab diesem Grad gilt ein Knoten als Hub: 90. Perzentil, mindestens 8. */
export function hubLimit(degrees: number[]) {
  if (degrees.length === 0) return 8
  const sorted = [...degrees].sort((a, b) => a - b)
  return Math.max(8, sorted[Math.floor(sorted.length * 0.9)] ?? 8)
}

export function related(start: string, edges: HighlightEdge[], degree: Map<string, number>): Set<string> {
  const sims = edges.filter((e) => e.relation === 'similar').map((e) => e.weight).sort((a, b) => a - b)
  // Zweiter Schritt über `similar` nur mit der stärkeren Hälfte der Kanten.
  const strongSimilar = sims.length ? sims[Math.floor(sims.length / 2)] : 0
  const adj = new Map<string, { other: string; strong: boolean }[]>()
  const add = (a: string, b: string, strong: boolean) => {
    let l = adj.get(a)
    if (!l) adj.set(a, (l = []))
    l.push({ other: b, strong })
  }
  for (const e of edges) {
    if (e.src === e.dst) continue
    const strong = e.relation !== 'similar' || e.weight >= strongSimilar
    add(e.src, e.dst, strong)
    add(e.dst, e.src, strong)
  }
  const limit = hubLimit([...degree.values()])
  const out = new Set([start])
  const first = adj.get(start) ?? []
  for (const { other } of first) out.add(other)
  for (const { other: mid, strong } of first) {
    if (!strong || (degree.get(mid) ?? 0) > limit) continue
    for (const { other, strong: s2 } of adj.get(mid) ?? []) if (s2) out.add(other)
  }
  return out
}
