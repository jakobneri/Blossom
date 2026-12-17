// Karten-Ansicht des Wissensgraphen: Themen sind Gebiete (Treemap), Unterthemen liegen
// darin, jeder Eintrag ist eine Parzelle. Verknüpfungen zwischen Themen sind Straßen,
// der Root-Knoten ist die Hauptstadt in der Mitte. Zoomen wie in einer Karten-App.
import { useEffect, useMemo, useRef, type MutableRefObject } from 'react'
import type { Graph, GraphEdge, GraphNode } from '../api.ts'
import { useI18n } from '../i18n.tsx'
import { Camera2D, clamp } from './canvasCamera.ts'
import { buildClusterTree } from './clusterTree.ts'
import type { Highlight } from './Scene.tsx'

interface Rect {
  x: number
  y: number
  w: number
  h: number
}
interface Item {
  val: number
  r: Rect
  cid?: number
  node?: GraphNode
}
interface Area {
  cid: number
  rect: Rect
  depth: number
  top: number
}
interface Cell {
  node: GraphNode
  rect: Rect
  top: number
}
interface MapModel {
  W: number
  H: number
  areas: Area[]
  cells: Cell[]
  centers: Map<number, { x: number; y: number }>
  roads: { a: number; b: number; n: number }[]
  rootNode: GraphNode | null
  clusterOf: Map<string, number>
  labelOf: (cid: number) => string
  hueOf: (cid: number) => number
}

const ZERO: Rect = { x: 0, y: 0, w: 0, h: 0 }

/** Squarified Treemap (Bruls et al.): schreibt `r` in jedes Item. */
function tile(items: Item[], x: number, y: number, w: number, h: number) {
  if (items.length === 0 || w <= 0 || h <= 0) return
  const total = items.reduce((s, n) => s + n.val, 0)
  const sc = (w * h) / total
  const list = items.slice().sort((a, b) => b.val - a.val)
  const worst = (row: Item[], sum: number, side: number) => {
    const a = sum * sc
    let mx = 0
    let mn = Infinity
    for (const n of row) {
      const v = n.val * sc
      mx = Math.max(mx, v)
      mn = Math.min(mn, v)
    }
    return Math.max((side * side * mx) / (a * a), (a * a) / (side * side * mn))
  }
  let i = 0
  let rx = x
  let ry = y
  let rw = w
  let rh = h
  while (i < list.length) {
    const side = Math.min(rw, rh)
    const row = [list[i]]
    let sum = list[i].val
    i++
    while (i < list.length && worst([...row, list[i]], sum + list[i].val, side) <= worst(row, sum, side)) {
      row.push(list[i])
      sum += list[i].val
      i++
    }
    const area = sum * sc
    if (rw >= rh) {
      const cw = area / rh
      let yy = ry
      for (const n of row) {
        const nh = (n.val * sc) / cw
        n.r = { x: rx, y: yy, w: cw, h: nh }
        yy += nh
      }
      rx += cw
      rw -= cw
    } else {
      const chh = area / rw
      let xx = rx
      for (const n of row) {
        const nw = (n.val * sc) / chh
        n.r = { x: xx, y: ry, w: nw, h: chh }
        xx += nw
      }
      ry += chh
      rh -= chh
    }
  }
}

function buildMap(
  nodes: GraphNode[],
  edges: GraphEdge[],
  clusters: Graph['clusters'],
  root: string | null,
  unassigned: string,
): MapModel {
  const tree = buildClusterTree(nodes, clusters, root, unassigned)
  const N = nodes.length
  const W = clamp(1500 + Math.sqrt(N) * 45, 1700, 3400)
  const H = W * 0.62
  const areas: Area[] = []
  const cells: Cell[] = []
  const centers = new Map<number, { x: number; y: number }>()
  const place = (cid: number, rect: Rect, depth: number, top: number) => {
    areas.push({ cid, rect, depth, top })
    centers.set(cid, { x: rect.x + rect.w / 2, y: rect.y + rect.h / 2 })
    const head = depth === 0 ? 30 : 22
    const pad = 5
    const items: Item[] = []
    for (const k of tree.kids.get(cid) ?? []) {
      const v = tree.total.get(k) ?? 0
      if (v > 0) items.push({ val: v, r: ZERO, cid: k })
    }
    for (const n of tree.own.get(cid) ?? []) items.push({ val: 1, r: ZERO, node: n })
    tile(items, rect.x + pad, rect.y + pad + head, rect.w - pad * 2, rect.h - pad * 2 - head)
    for (const it of items) {
      if (it.node) cells.push({ node: it.node, rect: it.r, top })
      else if (it.cid != null) place(it.cid, it.r, depth + 1, top)
    }
  }
  const topItems: Item[] = tree.tops.map((cid) => ({ val: tree.total.get(cid) ?? 1, r: ZERO, cid }))
  tile(topItems, 10, 10, W - 20, H - 20)
  for (const it of topItems) if (it.cid != null) place(it.cid, it.r, 0, it.cid)

  const pairs = new Map<string, { a: number; b: number; n: number }>()
  for (const e of edges) {
    if (e.relation === 'similar') continue
    const a = tree.clusterOf.get(e.src)
    const b = tree.clusterOf.get(e.dst)
    if (a == null || b == null || a === b || !centers.has(a) || !centers.has(b)) continue
    const key = a < b ? `${a}:${b}` : `${b}:${a}`
    const p = pairs.get(key)
    if (p) p.n++
    else pairs.set(key, { a: Math.min(a, b), b: Math.max(a, b), n: 1 })
  }
  const roads = [...pairs.values()].sort((p, q) => q.n - p.n).slice(0, 30)
  return { W, H, areas, cells, centers, roads, rootNode: tree.rootNode, clusterOf: tree.clusterOf, labelOf: tree.labelOf, hueOf: tree.hueOf }
}

const hsl = (h: number, s: number, l: number, a = 1) => `hsla(${h},${s}%,${l}%,${a})`
const KIND_COLOR: Record<string, string> = { note: '#F28DB2', knowledge: '#F5C26B', entity: '#EDEAF3', code: '#6FD3E8', tag: '#9aa3b8' }
const MINI_W = 120

function rr(c: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  const q = Math.min(r, w / 2, h / 2)
  c.beginPath()
  c.moveTo(x + q, y)
  c.arcTo(x + w, y, x + w, y + h, q)
  c.arcTo(x + w, y + h, x, y + h, q)
  c.arcTo(x, y + h, x, y, q)
  c.arcTo(x, y, x + w, y, q)
  c.closePath()
}

export function GraphMap({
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
  const model = useMemo(() => buildMap(nodes, edges, clusters, root, unassigned), [nodes, edges, clusters, root, unassigned])
  const live = useRef({ model, highlight, selectedId, onSelect })
  const stale = useRef(true)
  useEffect(() => {
    live.current = { model, highlight, selectedId, onSelect }
    stale.current = true
  }, [model, highlight, selectedId, onSelect])

  useEffect(() => {
    const canvas = canvasRef.current
    const wrap = wrapRef.current
    if (!canvas || !wrap) return
    const ctx = canvas.getContext('2d')
    if (!ctx) return
    const font = getComputedStyle(canvas).fontFamily || 'sans-serif'
    const cam = new Camera2D(canvas, wrap, { minK: 0.1, maxK: 14, onTap: (w, sx, sy) => tap(w, sx, sy) })
    const v = cam.v
    let raf = 0
    const home = () => {
      const m = live.current.model
      cam.fit({ x0: 0, y0: 0, x1: m.W, y1: m.H }, 16)
    }
    centerRef.current = home
    home()
    const miniH = () => Math.round((MINI_W * live.current.model.H) / live.current.model.W)

    const tap = (w: { x: number; y: number }, sx: number, sy: number) => {
      const { model: m, onSelect: select } = live.current
      const mh = miniH()
      const mx = 12
      const my = cam.H - mh - 12
      if (sx >= mx && sx <= mx + MINI_W && sy >= my && sy <= my + mh) {
        cam.flyTo(((sx - mx) / MINI_W) * m.W, ((sy - my) / mh) * m.H, v.k)
        return
      }
      if (m.rootNode && Math.hypot(w.x - m.W / 2, w.y - m.H / 2) < 40 + 8 / v.k) {
        select(m.rootNode)
        cam.flyTo(m.W / 2, m.H / 2, Math.max(v.k, 1))
        return
      }
      for (let i = m.cells.length - 1; i >= 0; i--) {
        const c = m.cells[i]
        const r = c.rect
        if (w.x >= r.x && w.x <= r.x + r.w && w.y >= r.y && w.y <= r.y + r.h) {
          select(c.node)
          cam.flyTo(r.x + r.w / 2, r.y + r.h / 2, clamp(160 / r.w, v.k, 14))
          return
        }
      }
      let best: Area | null = null
      for (const a of m.areas) {
        const r = a.rect
        if (w.x >= r.x && w.x <= r.x + r.w && w.y >= r.y && w.y <= r.y + r.h && (!best || a.depth > best.depth)) best = a
      }
      select(null)
      if (best) {
        const r = best.rect
        cam.flyTo(r.x + r.w / 2, r.y + r.h / 2, Math.min((cam.W * 0.85) / r.w, (cam.H * 0.5) / r.h, 14))
      }
    }

    const label = (c: CanvasRenderingContext2D, text: string, x: number, y: number, size: number, color: string, weight = 600, align: CanvasTextAlign = 'left') => {
      c.font = `${weight} ${size}px ${font}`
      c.textAlign = align
      c.textBaseline = 'middle'
      c.fillStyle = color
      c.fillText(text, x, y)
    }
    const cut = (s: string, px: number, size: number) => {
      const max = Math.max(3, Math.floor(px / (size * 0.58)))
      return s.length > max ? s.slice(0, max - 1) + '…' : s
    }

    const draw = () => {
      const { model: m, highlight: hl, selectedId: sel } = live.current
      const { W, H, dpr } = cam
      const k = v.k
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.fillStyle = '#0b1220'
      ctx.fillRect(0, 0, W, H)
      ctx.save()
      ctx.translate(v.x, v.y)
      ctx.scale(k, k)
      const vx0 = -v.x / k
      const vy0 = -v.y / k
      const vx1 = (W - v.x) / k
      const vy1 = (H - v.y) / k
      const dim = hl != null
      const visible = (r: Rect) => r.x < vx1 && r.x + r.w > vx0 && r.y < vy1 && r.y + r.h > vy0
      // Gebiete
      for (const a of m.areas) {
        const r = a.rect
        if (!visible(r) || Math.min(r.w, r.h) * k < 3) continue
        const hue = m.hueOf(a.top)
        if (a.depth === 0) {
          ctx.fillStyle = hsl(hue, 38, 16)
          rr(ctx, r.x, r.y, r.w, r.h, 14)
          ctx.fill()
          if (k > 0.25) {
            for (let i = 1; i <= 3; i++) {
              ctx.strokeStyle = hsl(hue, 50, 60, 0.1 / i + 0.03)
              ctx.lineWidth = 1 / k
              rr(ctx, r.x + i * 9, r.y + i * 9, r.w - i * 18, r.h - i * 18, 14)
              ctx.stroke()
            }
          }
          ctx.strokeStyle = hsl(hue, 60, 58, 0.7)
          ctx.lineWidth = 2 / k
          rr(ctx, r.x, r.y, r.w, r.h, 14)
          ctx.stroke()
        } else {
          ctx.fillStyle = hsl(hue, 34, 22)
          rr(ctx, r.x, r.y, r.w, r.h, 9)
          ctx.fill()
          ctx.strokeStyle = hsl(hue, 50, 62, 0.4)
          ctx.lineWidth = 1.2 / k
          ctx.stroke()
        }
      }
      // Parzellen: Einträge
      const lit = (id: string) => !dim || hl.nodes.has(id)
      for (const c of m.cells) {
        const r = c.rect
        if (!visible(r)) continue
        const px = Math.min(r.w, r.h) * k
        if (px < 1.2) continue
        const n = c.node
        const col = KIND_COLOR[n.kind] ?? '#9aa3b8'
        ctx.globalAlpha = lit(n.id) ? 1 : 0.25
        ctx.fillStyle = hsl(m.hueOf(c.top), 30, 29)
        if (px < 7) {
          ctx.fillRect(r.x, r.y, r.w, r.h)
          ctx.fillStyle = col
          ctx.fillRect(r.x + r.w * 0.25, r.y + r.h * 0.25, r.w * 0.5, r.h * 0.5)
        } else {
          rr(ctx, r.x + 0.5, r.y + 0.5, r.w - 1, r.h - 1, 5)
          ctx.fill()
          const cx = r.x + r.w / 2
          const cy = r.y + r.h / 2
          const s = Math.min(r.w, r.h) * 0.22
          ctx.fillStyle = col
          if (n.kind === 'knowledge') {
            ctx.beginPath()
            ctx.moveTo(cx, cy - s * 1.3)
            ctx.lineTo(cx + s * 1.3, cy)
            ctx.lineTo(cx, cy + s * 1.3)
            ctx.lineTo(cx - s * 1.3, cy)
            ctx.closePath()
            ctx.fill()
          } else if (n.kind === 'code') ctx.fillRect(cx - s, cy - s, s * 2, s * 2)
          else {
            ctx.beginPath()
            ctx.arc(cx, cy, s * (n.kind === 'entity' ? 1.2 : 1), 0, 7)
            ctx.fill()
          }
        }
        if (n.id === sel) {
          ctx.globalAlpha = 1
          ctx.strokeStyle = '#fff'
          ctx.lineWidth = 2.4 / k
          rr(ctx, r.x, r.y, r.w, r.h, 6)
          ctx.stroke()
        }
        ctx.globalAlpha = 1
      }
      // Straßen
      ctx.lineCap = 'round'
      const selCluster = sel ? m.clusterOf.get(sel) : undefined
      for (const rd of m.roads) {
        const a = m.centers.get(rd.a)
        const b = m.centers.get(rd.b)
        if (!a || !b) continue
        const hot = selCluster != null && (rd.a === selCluster || rd.b === selCluster)
        const dx = b.x - a.x
        const dy = b.y - a.y
        const bx = (a.x + b.x) / 2 - dy * 0.12
        const by = (a.y + b.y) / 2 + dx * 0.12
        const wd = Math.min(3, 0.7 + Math.log2(rd.n) * 0.4) / k
        ctx.strokeStyle = 'rgba(8,10,16,.55)'
        ctx.lineWidth = wd * 1.8 + (hot ? 3 / k : 0)
        ctx.beginPath()
        ctx.moveTo(a.x, a.y)
        ctx.quadraticCurveTo(bx, by, b.x, b.y)
        ctx.stroke()
        ctx.strokeStyle = hot ? '#FBD3E0' : dim ? 'rgba(242,141,178,.2)' : 'rgba(242,141,178,.5)'
        ctx.lineWidth = wd
        ctx.beginPath()
        ctx.moveTo(a.x, a.y)
        ctx.quadraticCurveTo(bx, by, b.x, b.y)
        ctx.stroke()
      }
      // Hauptstadt (Root)
      const cx = m.W / 2
      const cy = m.H / 2
      for (const a of m.areas) {
        if (a.depth !== 0) continue
        const c = m.centers.get(a.cid)
        if (!c) continue
        ctx.strokeStyle = 'rgba(251,211,224,.16)'
        ctx.lineWidth = 6 / k
        ctx.beginPath()
        ctx.moveTo(cx, cy)
        ctx.lineTo(c.x, c.y)
        ctx.stroke()
      }
      if (m.rootNode) {
        const g = ctx.createRadialGradient(cx, cy, 0, cx, cy, 90)
        g.addColorStop(0, 'rgba(251,211,224,.5)')
        g.addColorStop(1, 'rgba(242,141,178,0)')
        ctx.fillStyle = g
        ctx.beginPath()
        ctx.arc(cx, cy, 90, 0, 7)
        ctx.fill()
        ctx.fillStyle = '#FBD3E0'
        ctx.strokeStyle = '#0b1220'
        ctx.lineWidth = 4 / k
        ctx.beginPath()
        ctx.arc(cx, cy, 30, 0, 7)
        ctx.fill()
        ctx.stroke()
        if (sel === m.rootNode.id) {
          ctx.strokeStyle = '#fff'
          ctx.lineWidth = 2 / k
          ctx.beginPath()
          ctx.arc(cx, cy, 38, 0, 7)
          ctx.stroke()
        }
      }
      ctx.restore()
      // Beschriftungen in Bildschirmgröße
      for (const a of m.areas) {
        const r = a.rect
        const px = r.w * k
        const py = r.h * k
        if (px < 70 || py < 34 || !visible(r)) continue
        const sx = Math.max(r.x * k + v.x, 0) + (a.depth === 0 ? 14 : 9)
        const sy = Math.max(r.y * k + v.y, 0) + (a.depth === 0 ? 20 : 13)
        const text = m.labelOf(a.cid)
        if (a.depth === 0) label(ctx, cut(text.toUpperCase(), px - 24, 15), sx, sy, 15, hsl(m.hueOf(a.top), 80, 84), 700)
        else label(ctx, cut(text, px - 16, 11.5), sx, sy, 11.5, hsl(m.hueOf(a.top), 70, 82))
      }
      if (k > 1.6) {
        let drawn = 0
        for (const c of m.cells) {
          if (drawn > 150) break
          const r = c.rect
          if (!visible(r) || r.w * k < 100 || r.h * k < 36 || !lit(c.node.id)) continue
          label(ctx, cut(c.node.label, r.w * k - 10, 10.5), (r.x + r.w / 2) * k + v.x, (r.y + r.h) * k + v.y - 10, 10.5, '#d8d5e4', 500, 'center')
          drawn++
        }
      }
      if (m.rootNode) label(ctx, m.rootNode.label, cx * k + v.x, cy * k + v.y + (30 * k + 14), 14, '#FBD3E0', 700, 'center')
      // Minimap
      const mh = miniH()
      const mx = 12
      const my = H - mh - 12
      ctx.fillStyle = 'rgba(11,18,32,.92)'
      rr(ctx, mx - 4, my - 4, MINI_W + 8, mh + 8, 8)
      ctx.fill()
      ctx.strokeStyle = '#2c3044'
      ctx.lineWidth = 1
      ctx.stroke()
      for (const a of m.areas) {
        if (a.depth !== 0) continue
        const r = a.rect
        ctx.fillStyle = hsl(m.hueOf(a.top), 45, 38)
        ctx.fillRect(mx + (r.x / m.W) * MINI_W, my + (r.y / m.H) * mh, (r.w / m.W) * MINI_W - 1, (r.h / m.H) * mh - 1)
      }
      const ax = clamp(vx0, 0, m.W)
      const ay = clamp(vy0, 0, m.H)
      ctx.strokeStyle = '#fff'
      ctx.lineWidth = 1.2
      ctx.strokeRect(mx + (ax / m.W) * MINI_W, my + (ay / m.H) * mh, ((Math.min(vx1, m.W) - ax) / m.W) * MINI_W, ((Math.min(vy1, m.H) - ay) / m.H) * mh)
    }

    const loop = () => {
      raf = requestAnimationFrame(loop)
      cam.step()
      if (cam.dirty || stale.current) {
        cam.dirty = false
        stale.current = false
        draw()
      }
    }
    raf = requestAnimationFrame(loop)
    return () => {
      cancelAnimationFrame(raf)
      cam.dispose()
    }
  }, [centerRef, stale])

  return (
    <div className="garden-wrap map-wrap" ref={wrapRef}>
      <canvas ref={canvasRef} className="garden-canvas" role="img" aria-label={t('graph.mapAria')} />
    </div>
  )
}
