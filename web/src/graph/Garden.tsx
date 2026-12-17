// Garten-Ansicht des Wissensgraphen: Themen wachsen als Bäume, Notizen blühen,
// Agent-Wissen reift als Frucht, Code ist Laub. Verknüpfungen zwischen Themen
// laufen als Wurzelnetz unter der Erde, der Root-Knoten (Jakob) ist der Mond.
// Reines Canvas-2D, kein three.js: so bleibt die Ansicht auf dem Handy leicht.
import { useEffect, useMemo, useRef, type MutableRefObject } from 'react'
import type { Graph, GraphEdge, GraphNode } from '../api.ts'
import { useI18n } from '../i18n.tsx'
import { Camera2D, clamp } from './canvasCamera.ts'
import { UNASSIGNED, buildClusterTree } from './clusterTree.ts'
import type { Highlight } from './Scene.tsx'

const DAY = 864e5

interface Branch {
  cid: number
  x0: number
  y0: number
  cx: number
  cy: number
  x1: number
  y1: number
  w0: number
  w1: number
  hue: number
}
interface Bloom {
  node: GraphNode
  x: number
  y: number
  r: number
  phase: number
  rot: number
  age: number
}
interface Model {
  branches: Branch[]
  blooms: Bloom[]
  tips: Map<number, { x: number; y: number; label: string; top: boolean }>
  roots: { a: number; b: number; ax: number; bx: number; n: number }[]
  rootX: Map<number, number>
  tops: { cid: number; x: number; label: string; hue: number }[]
  moon: { x: number; y: number; r: number }
  rootNode: GraphNode | null
  clusterOf: Map<string, number>
  bounds: { x0: number; y0: number; x1: number; y1: number }
}

function hash(s: string): number {
  let h = 2166136261
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i)
    h = Math.imul(h, 16777619)
  }
  return h >>> 0
}
function rng(seed: number): () => number {
  let a = seed
  return () => {
    a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}
const hsl = (h: number, s: number, l: number, a = 1) => `hsla(${h},${s}%,${l}%,${a})`

/** Nach oben gerichteten Winkel erzwingen (Äste wachsen nie in die Erde). */
function upward(a: number): number {
  const full = Math.PI * 2
  a = ((((a + Math.PI) % full) + full) % full) - Math.PI
  if (a > -0.25) return a < Math.PI / 2 ? -0.25 : -Math.PI + 0.25
  if (a < -Math.PI + 0.25) return -Math.PI + 0.25
  return a
}
const bez = (b: Branch, t: number) => ({
  x: (1 - t) * (1 - t) * b.x0 + 2 * (1 - t) * t * b.cx + t * t * b.x1,
  y: (1 - t) * (1 - t) * b.y0 + 2 * (1 - t) * t * b.cy + t * t * b.y1,
})
const tangent = (b: Branch, t: number) =>
  Math.atan2(2 * (1 - t) * (b.cy - b.y0) + 2 * t * (b.y1 - b.cy), 2 * (1 - t) * (b.cx - b.x0) + 2 * t * (b.x1 - b.cx))

function buildGarden(
  nodes: GraphNode[],
  edges: GraphEdge[],
  clusters: Graph['clusters'],
  root: string | null,
  unassignedLabel: string,
): Model {
  const tree = buildClusterTree(nodes, clusters, root, unassignedLabel)
  const { rootNode, clusterOf, own, kids, total } = tree
  const planted = tree.tops
  const now = Date.now()

  const branches: Branch[] = []
  const blooms: Bloom[] = []
  const tips: Model['tips'] = new Map()
  const rootX = new Map<number, number>()
  const treeInfo: Model['tops'] = []
  const labelOf = tree.labelOf

  const grow = (cid: number, x: number, y: number, ang: number, w0: number, hue: number, topLevel: boolean) => {
    const r = rng(hash('c' + cid))
    const sz = total.get(cid) ?? 1
    const len = topLevel ? clamp(170 + Math.sqrt(sz) * 17, 200, 620) : clamp(70 + Math.sqrt(sz) * 13, 80, 330)
    const bend = (r() - 0.5) * 0.55
    const x1 = x + Math.cos(ang) * len
    const y1 = y + Math.sin(ang) * len
    const nx = -Math.sin(ang)
    const ny = Math.cos(ang)
    const b: Branch = {
      cid,
      x0: x,
      y0: y,
      cx: (x + x1) / 2 + nx * bend * len * 0.5,
      cy: (y + y1) / 2 + ny * bend * len * 0.5,
      x1,
      y1,
      w0,
      w1: Math.max(1.2, w0 * 0.55),
      hue,
    }
    branches.push(b)
    tips.set(cid, { x: x1, y: y1, label: labelOf(cid), top: topLevel })
    const sub = kids.get(cid) ?? []
    sub.forEach((k, i) => {
      const t = 0.26 + (0.7 * (i + 0.5)) / sub.length
      const p = bez(b, t)
      const side = i % 2 ? 1 : -1
      grow(k, p.x, p.y, upward(tangent(b, t) + side * (0.5 + r() * 0.5)), Math.max(1.8, w0 * 0.5), hue, false)
    })
    const mine = (own.get(cid) ?? []).slice().sort((a, b2) => (b2.updated_at ?? 0) - (a.updated_at ?? 0))
    const m = mine.length
    mine.forEach((n, i) => {
      let px: number
      let py: number
      if (m <= 14) {
        const t = 0.45 + (0.55 * (i + 0.5)) / m
        const p = bez(b, t)
        const off = (i % 2 ? 1 : -1) * (10 + r() * 14)
        const tn = tangent(b, t)
        px = p.x - Math.sin(tn) * off
        py = p.y + Math.cos(tn) * off
      } else {
        // Viele Einträge: Krone nach Sonnenblumen-Muster um die Astspitze
        const p = bez(b, 0.82)
        const rr = 11 * Math.sqrt(i + 1)
        const a = i * 2.39996
        px = p.x + Math.cos(a) * rr
        py = p.y + Math.sin(a) * rr * 0.8 - rr * 0.15
      }
      const age = n.updated_at ? (now - n.updated_at) / DAY : 90
      blooms.push({
        node: n,
        x: px,
        y: py,
        r: n.kind === 'note' ? 10 : n.kind === 'entity' ? 8.5 : n.kind === 'knowledge' ? 7.5 : n.kind === 'code' ? 6 : 5,
        phase: r() * 6.28,
        rot: r() * 6.28,
        age,
      })
    })
  }

  let cursor = 0
  planted.forEach((cid, i) => {
    const sz = total.get(cid) ?? 1
    const half = clamp(220 + Math.sqrt(sz) * 38, 260, 640)
    const x = cursor + half
    cursor += half * 2
    const hue = tree.hueOf(cid)
    rootX.set(cid, x)
    treeInfo.push({ cid, x, label: labelOf(cid), hue })
    grow(cid, x, 0, -Math.PI / 2 + (i % 2 ? 0.05 : -0.05), 22, hue, true)
  })
  // Wurzelpunkte der Unterthemen: unter dem Stamm des Oberthemas
  const topOf = new Map<number, number>()
  const mark = (cid: number, top: number) => {
    topOf.set(cid, top)
    ;(kids.get(cid) ?? []).forEach((k) => mark(k, top))
  }
  planted.forEach((c) => mark(c, c))
  for (const [cid, top] of topOf) {
    if (cid !== top) rootX.set(cid, (rootX.get(top) ?? 0) + ((hash('r' + cid) % 1000) / 1000 - 0.5) * 220)
  }

  // Verknüpfungen zwischen Themen (ohne Ähnlichkeits-Kanten) als Wurzeln
  const pairs = new Map<string, { a: number; b: number; n: number }>()
  for (const e of edges) {
    if (e.relation === 'similar') continue
    const a = clusterOf.get(e.src)
    const b = clusterOf.get(e.dst)
    if (a == null || b == null || a === b || !rootX.has(a) || !rootX.has(b)) continue
    const key = a < b ? `${a}:${b}` : `${b}:${a}`
    const p = pairs.get(key)
    if (p) p.n++
    else pairs.set(key, { a: Math.min(a, b), b: Math.max(a, b), n: 1 })
  }
  const roots = [...pairs.values()]
    .sort((p, q) => q.n - p.n)
    .slice(0, 90)
    .map((p) => ({ ...p, ax: rootX.get(p.a) ?? 0, bx: rootX.get(p.b) ?? 0 }))

  const width = Math.max(cursor, 600)
  const moon = { x: width / 2, y: -Math.min(900, 520 + width * 0.12), r: 46 }
  const topY = Math.min(0, ...branches.map((b) => Math.min(b.y1, b.cy)))
  const bounds = { x0: -120, x1: width + 120, y0: Math.min(topY, moon.y) - 120, y1: 240 }
  return { branches, blooms, tips, roots, rootX, tops: treeInfo, moon, rootNode, clusterOf, bounds }
}

export function Garden({
  nodes,
  edges,
  clusters,
  root,
  highlight,
  selectedId,
  onSelect,
  centerRef,
}: {
  nodes: GraphNode[]
  edges: GraphEdge[]
  clusters: Graph['clusters']
  root: string | null
  highlight: Highlight | null
  selectedId: string | null
  onSelect: (n: GraphNode | null) => void
  centerRef: MutableRefObject<() => void>
}) {
  const { t } = useI18n()
  const wrapRef = useRef<HTMLDivElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const unassigned = t('graph.gardenUnassigned')
  const model = useMemo(() => buildGarden(nodes, edges, clusters, root, unassigned), [nodes, edges, clusters, root, unassigned])
  // Der Zeichenschleife jeweils den neuesten Stand geben, ohne sie neu zu starten.
  const live = useRef({ model, highlight, selectedId, onSelect })
  useEffect(() => {
    live.current = { model, highlight, selectedId, onSelect }
  }, [model, highlight, selectedId, onSelect])

  useEffect(() => {
    const canvas = canvasRef.current
    const wrap = wrapRef.current
    if (!canvas || !wrap) return
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false
    const font = getComputedStyle(canvas).fontFamily || 'sans-serif'
    const cam = new Camera2D(canvas, wrap, { minK: 0.06, maxK: 6, onTap: (w) => tap(w) })
    const v = cam.v
    let raf = 0
    const stars = Array.from({ length: 90 }, (_, i) => {
      const r = rng(i + 11)
      return { x: r(), y: r() * 0.85, s: r() * 1.4 + 0.3, p: r() * 6 }
    })

    const fit = () => {
      const b = live.current.model.bounds
      const k = clamp(Math.min((cam.W - 40) / (b.x1 - b.x0), (cam.H - 120) / (b.y1 - b.y0)), 0.06, 1.2)
      // Auf schmalen Bildschirmen nicht auf Briefmarkengröße schrumpfen: Mitte zeigen, wischen.
      const kk = cam.W < 700 ? Math.max(k, 0.3) : k
      const m = live.current.model
      const cx = cam.W < 700 ? m.moon.x : (b.x0 + b.x1) / 2
      v.k = kk
      v.x = cam.W / 2 - cx * kk
      v.y = cam.H * 0.7
      if (cam.W >= 700) v.y = cam.H / 2 - ((b.y0 + b.y1) / 2) * kk
      cam.dirty = true
    }
    centerRef.current = fit
    fit()

    const tap = (w: { x: number; y: number }) => {
      const { model: m, onSelect: select } = live.current
      let best: { node: GraphNode; x: number; y: number; d: number } | null = null
      const lim = Math.max(18 / v.k, 0)
      for (const b of m.blooms) {
        const d = Math.hypot(b.x - w.x, b.y - w.y)
        if (d < Math.max(b.r + 4 / v.k, lim) && (!best || d < best.d)) best = { node: b.node, x: b.x, y: b.y, d }
      }
      if (!best && m.rootNode && Math.hypot(m.moon.x - w.x, m.moon.y - w.y) < m.moon.r + 10 / v.k) {
        best = { node: m.rootNode, x: m.moon.x, y: m.moon.y, d: 0 }
      }
      if (best) {
        select(best.node)
        cam.flyTo(best.x, best.y, Math.max(v.k, best.node.id === m.rootNode?.id ? 0.3 : 1.6))
      } else select(null)
      cam.dirty = true
    }

    const drawBloom = (c: CanvasRenderingContext2D, b: Bloom, sway: number, simple: boolean) => {
      const n = b.node
      c.save()
      c.translate(b.x, b.y)
      c.rotate(sway)
      const R = b.r
      if (simple) {
        c.fillStyle = n.kind === 'knowledge' ? '#F5C26B' : n.kind === 'code' ? '#4FC3D9' : n.kind === 'entity' ? '#EDEAF3' : '#F6A3C2'
        c.beginPath()
        c.arc(0, 0, R * 0.7, 0, 7)
        c.fill()
      } else if (n.kind === 'note' || n.kind === 'tag') {
        if (b.age < 7) {
          c.fillStyle = '#E0578C'
          c.beginPath()
          c.ellipse(0, -R * 0.2, R * 0.42, R * 0.75, 0, 0, 7)
          c.fill()
          c.fillStyle = '#F9A9C6'
          c.beginPath()
          c.ellipse(0, -R * 0.35, R * 0.18, R * 0.4, 0, 0, 7)
          c.fill()
        } else {
          const old = b.age >= 60
          const petals = old ? 3 : 5
          c.fillStyle = old ? 'rgba(236,200,214,.75)' : '#F6A3C2'
          for (let i = 0; i < petals; i++) {
            c.rotate((Math.PI * 2) / petals)
            c.beginPath()
            c.ellipse(0, -R * 0.55, R * 0.38, R * 0.62, 0, 0, 7)
            c.fill()
          }
          c.fillStyle = old ? '#b9a27a' : '#F5C26B'
          c.beginPath()
          c.arc(0, 0, R * 0.2, 0, 7)
          c.fill()
        }
      } else if (n.kind === 'knowledge') {
        const g = c.createRadialGradient(-R * 0.3, -R * 0.3, 1, 0, 0, R)
        g.addColorStop(0, n.expired ? '#d9d2c2' : '#FFE3A3')
        g.addColorStop(1, n.expired ? '#8a8272' : '#E3A23B')
        c.fillStyle = g
        c.beginPath()
        c.arc(0, 0, R, 0, 7)
        c.fill()
        c.strokeStyle = '#6a8a4a'
        c.lineWidth = 1.5
        c.beginPath()
        c.moveTo(0, -R)
        c.lineTo(2, -R - 4)
        c.stroke()
      } else if (n.kind === 'entity') {
        c.fillStyle = '#0D0F15'
        c.strokeStyle = '#EDEAF3'
        c.lineWidth = 1.8
        c.beginPath()
        c.arc(0, 0, R, 0, 7)
        c.fill()
        c.stroke()
        c.fillStyle = '#EDEAF3'
        c.beginPath()
        c.arc(0, 0, R * 0.4, 0, 7)
        c.fill()
      } else {
        c.rotate(b.rot)
        c.fillStyle = '#4FC3D9'
        c.beginPath()
        c.moveTo(0, -R)
        c.quadraticCurveTo(R * 0.9, -R * 0.1, 0, R)
        c.quadraticCurveTo(-R * 0.9, -R * 0.1, 0, -R)
        c.fill()
      }
      c.restore()
    }

    const label = (c: CanvasRenderingContext2D, text: string, x: number, y: number, size: number, color: string, weight = 500) => {
      c.font = `${weight} ${size}px ${font}`
      c.textAlign = 'center'
      c.textBaseline = 'middle'
      c.lineWidth = 3
      c.strokeStyle = 'rgba(13,15,21,.85)'
      c.lineJoin = 'round'
      c.strokeText(text, x, y)
      c.fillStyle = color
      c.fillText(text, x, y)
    }

    const draw = (time: number) => {
      const { model: m, highlight: hl, selectedId: sel } = live.current
      const { W, H, dpr } = cam
      const k = v.k
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      const sky = ctx.createLinearGradient(0, 0, 0, H)
      sky.addColorStop(0, '#0c0e18')
      sky.addColorStop(1, '#241a2c')
      ctx.fillStyle = sky
      ctx.fillRect(0, 0, W, H)
      for (const s of stars) {
        ctx.globalAlpha = reduce ? 0.5 : 0.35 + 0.35 * Math.sin(time * 0.8 + s.p)
        ctx.fillStyle = '#EDEAF3'
        ctx.fillRect((((s.x * W * 1.2 + v.x * 0.06) % W) + W) % W, s.y * H, s.s, s.s)
      }
      ctx.globalAlpha = 1
      ctx.save()
      ctx.translate(v.x, v.y)
      ctx.scale(k, k)
      const left = -v.x / k - 100
      const right = (W - v.x) / k + 100
      const dimming = hl != null
      const lit = (id: string) => !dimming || hl.nodes.has(id)
      // Mond (Root) mit Strahlen zu den Baumkronen
      const mg = ctx.createRadialGradient(m.moon.x, m.moon.y, 0, m.moon.x, m.moon.y, m.moon.r * 4)
      mg.addColorStop(0, 'rgba(251,211,224,.45)')
      mg.addColorStop(1, 'rgba(242,141,178,0)')
      ctx.fillStyle = mg
      ctx.beginPath()
      ctx.arc(m.moon.x, m.moon.y, m.moon.r * 4, 0, 7)
      ctx.fill()
      for (const tp of m.tops) {
        const tip = m.tips.get(tp.cid)
        if (!tip) continue
        const g = ctx.createLinearGradient(m.moon.x, m.moon.y, tip.x, tip.y)
        g.addColorStop(0, 'rgba(251,211,224,.2)')
        g.addColorStop(1, 'rgba(251,211,224,0)')
        ctx.strokeStyle = g
        ctx.lineWidth = 1 + 2 / k
        ctx.beginPath()
        ctx.moveTo(m.moon.x, m.moon.y)
        ctx.lineTo(tip.x, tip.y)
        ctx.stroke()
      }
      ctx.fillStyle = '#FBD3E0'
      ctx.beginPath()
      ctx.arc(m.moon.x, m.moon.y, m.moon.r, 0, 7)
      ctx.fill()
      ctx.fillStyle = 'rgba(242,141,178,.22)'
      for (const [dx, dy, r] of [[-14, -8, 10], [12, 10, 13], [8, -18, 6]]) {
        ctx.beginPath()
        ctx.arc(m.moon.x + dx, m.moon.y + dy, r, 0, 7)
        ctx.fill()
      }
      if (m.rootNode && sel === m.rootNode.id) {
        ctx.strokeStyle = '#fff'
        ctx.lineWidth = 2 / k
        ctx.beginPath()
        ctx.arc(m.moon.x, m.moon.y, m.moon.r + 8, 0, 7)
        ctx.stroke()
      }
      // Erde
      const gr = ctx.createLinearGradient(0, 0, 0, 1100)
      gr.addColorStop(0, '#1d1722')
      gr.addColorStop(0.35, '#120f18')
      gr.addColorStop(1, '#08090d')
      ctx.fillStyle = gr
      ctx.fillRect(left, 0, right - left, 30000)
      ctx.strokeStyle = 'rgba(120,200,150,.35)'
      ctx.lineWidth = 2 / k
      ctx.beginPath()
      ctx.moveTo(left, 0)
      ctx.lineTo(right, 0)
      ctx.stroke()
      // Wurzelnetz: Verknüpfungen zwischen Themen
      for (const r of m.roots) {
        const d = Math.abs(r.ax - r.bx)
        const dep = 90 + d * 0.28
        ctx.strokeStyle = dimming ? 'rgba(111,211,232,.1)' : 'rgba(111,211,232,.38)'
        ctx.lineWidth = Math.min(4, 1 + Math.log2(r.n)) / k + 0.3
        ctx.beginPath()
        ctx.moveTo(r.ax, 3)
        ctx.bezierCurveTo(r.ax, dep, r.bx, dep, r.bx, 3)
        ctx.stroke()
        if (!reduce) {
          const tt = (time * 0.06 + (hash(r.a + ':' + r.b) % 100) / 100) % 1
          const u = 1 - tt
          const px = u * u * u * r.ax + 3 * u * u * tt * r.ax + 3 * u * tt * tt * r.bx + tt * tt * tt * r.bx
          const py = u * u * u * 3 + 3 * u * u * tt * dep + 3 * u * tt * tt * dep + tt * tt * tt * 3
          ctx.fillStyle = '#FBD3E0'
          ctx.beginPath()
          ctx.arc(px, py, 2.6 / Math.sqrt(k) + 0.6, 0, 7)
          ctx.fill()
        }
      }
      // Äste
      const selCluster = sel ? m.clusterOf.get(sel) : undefined
      for (const b of m.branches) {
        const hot = selCluster === b.cid
        const N = 9
        let prev = bez(b, 0)
        ctx.lineCap = 'round'
        ctx.globalAlpha = dimming && !hot ? 0.45 : 1
        for (let i = 1; i <= N; i++) {
          const p = bez(b, i / N)
          ctx.strokeStyle = hsl(b.hue, 26, 26 + i * 1.8 + (hot ? 14 : 0))
          ctx.lineWidth = b.w0 + (b.w1 - b.w0) * (i / N)
          ctx.beginPath()
          ctx.moveTo(prev.x, prev.y)
          ctx.lineTo(p.x, p.y)
          ctx.stroke()
          prev = p
        }
        ctx.globalAlpha = 1
      }
      // Blüten, Früchte, Laub
      const simple = k < 0.22
      const vx0 = -v.x / k - 40
      const vx1 = (W - v.x) / k + 40
      const vy0 = -v.y / k - 40
      const vy1 = (H - v.y) / k + 40
      for (const b of m.blooms) {
        if (b.x < vx0 || b.x > vx1 || b.y < vy0 || b.y > vy1) continue
        ctx.globalAlpha = lit(b.node.id) ? 1 : 0.22
        drawBloom(ctx, b, reduce || simple ? 0 : Math.sin(time * 1.3 + b.phase) * 0.16, simple)
        if (b.node.id === sel) {
          ctx.globalAlpha = 1
          ctx.strokeStyle = '#fff'
          ctx.lineWidth = 2 / k
          ctx.beginPath()
          ctx.arc(b.x, b.y, b.r + 6, 0, 7)
          ctx.stroke()
        }
      }
      ctx.globalAlpha = 1
      ctx.restore()
      // Beschriftungen in Bildschirmgröße
      for (const tp of m.tops) {
        const x = (m.rootX.get(tp.cid) ?? 0) * k + v.x
        if (x < -120 || x > W + 120) continue
        label(ctx, tp.label.toUpperCase(), x, clamp(v.y + 46 * k + 14, 70, H - 24), clamp(15 * k, 12, 22), hsl(tp.hue, 70, 78, 0.95), 700)
      }
      if (m.rootNode) label(ctx, m.rootNode.label, m.moon.x * k + v.x, (m.moon.y + m.moon.r + 26) * k + v.y, 15, '#FBD3E0', 700)
      if (k > 0.5) {
        for (const [cid, tip] of m.tips) {
          if (tip.top || cid === UNASSIGNED) continue
          const x = tip.x * k + v.x
          const y = tip.y * k + v.y - 12
          if (x < -80 || x > W + 80 || y < -20 || y > H) continue
          label(ctx, tip.label, x, y, 11.5, '#EDEAF3', 600)
        }
      }
      if (k > 1.6 || dimming) {
        let drawn = 0
        for (const b of m.blooms) {
          if (drawn > 120) break
          if (dimming ? !hl.nodes.has(b.node.id) : false) continue
          const x = b.x * k + v.x
          const y = b.y * k + v.y - b.r * k - 8
          if (x < -60 || x > W + 60 || y < -20 || y > H) continue
          label(ctx, b.node.label.length > 28 ? b.node.label.slice(0, 27) + '…' : b.node.label, x, y, 10.5, '#d8d5e4')
          drawn++
        }
      }
    }

    const loop = (now: number) => {
      raf = requestAnimationFrame(loop)
      cam.step()
      if (cam.dirty || !reduce) {
        cam.dirty = false
        draw(now / 1000)
      }
    }
    raf = requestAnimationFrame(loop)
    return () => {
      cancelAnimationFrame(raf)
      cam.dispose()
    }
  }, [centerRef])

  return (
    <div className="garden-wrap" ref={wrapRef}>
      <canvas ref={canvasRef} className="garden-canvas" role="img" aria-label={t('graph.gardenAria')} />
    </div>
  )
}
