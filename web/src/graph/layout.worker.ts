// Force-Layout im Web Worker (Spec §14), damit die Seite bei 5.000 Knoten flüssig bleibt.
// Schickt Zwischenstände, damit der Graph sofort sichtbar ist und sich dann setzt.
import { forceCenter, forceLink, forceManyBody, forceSimulation, forceX, forceY, forceZ } from 'd3-force-3d'

export interface LayoutRequest {
  nodes: { id: string; degree: number }[]
  links: { source: string; target: string; weight: number }[]
}

export interface LayoutUpdate {
  positions: Float32Array // x,y,z je Knoten in Eingabereihenfolge
  done: boolean
}

type SimNode = { id: string; degree: number; x?: number; y?: number; z?: number }
type SimLink = { source: string | SimNode; target: string | SimNode; weight: number }

self.onmessage = (e: MessageEvent<LayoutRequest>) => {
  const nodes: SimNode[] = e.data.nodes.map((n) => ({ ...n }))
  const links = e.data.links.map((l) => ({ ...l }))
  const sim = forceSimulation<SimNode>(nodes, 3)
    .force(
      'link',
      forceLink<SimNode, SimLink>(links)
        .id((d) => d.id)
        .distance((l) => 20 + 30 * (1 - Math.min(1, l.weight)))
        .strength((l) => 0.3 + 0.5 * Math.min(1, l.weight)),
    )
    .force('charge', forceManyBody().strength(-25).theta(1.2).distanceMax(400))
    .force('center', forceCenter())
    // Leichte Schwerkraft: Knoten ohne Kanten treiben nicht davon.
    .force('x', forceX(0).strength(0.03))
    .force('y', forceY(0).strength(0.03))
    .force('z', forceZ(0).strength(0.03))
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
