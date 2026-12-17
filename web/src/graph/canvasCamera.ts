// Gemeinsame 2D-Kamera für die Canvas-Ansichten (Garten, Karte): Ziehen, Pinch-Zoom,
// Mausrad, Tippen und sanfte Kamerafahrten. Die Ansicht `v` bleibt dasselbe Objekt.
export interface View {
  x: number
  y: number
  k: number
}

export const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v))

export class Camera2D {
  readonly v: View = { x: 0, y: 0, k: 1 }
  W = 0
  H = 0
  dpr = 1
  dirty = true
  private tween: { from: View; to: View; t0: number; ms: number } | null = null
  private ptrs = new Map<number, { x: number; y: number }>()
  private moved = 0
  private multi = false
  private ro: ResizeObserver
  private canvas: HTMLCanvasElement
  private opts: { minK: number; maxK: number; onTap: (world: { x: number; y: number }, sx: number, sy: number) => void }

  constructor(
    canvas: HTMLCanvasElement,
    wrap: HTMLElement,
    opts: { minK: number; maxK: number; onTap: (world: { x: number; y: number }, sx: number, sy: number) => void },
  ) {
    this.canvas = canvas
    this.opts = opts
    this.resize(wrap)
    this.ro = new ResizeObserver(() => this.resize(wrap))
    this.ro.observe(wrap)
    canvas.addEventListener('pointerdown', this.onDown)
    canvas.addEventListener('pointermove', this.onMove)
    canvas.addEventListener('pointerup', this.onUp)
    canvas.addEventListener('pointercancel', this.onUp)
    canvas.addEventListener('wheel', this.onWheel, { passive: false })
  }

  dispose() {
    this.ro.disconnect()
    const c = this.canvas
    c.removeEventListener('pointerdown', this.onDown)
    c.removeEventListener('pointermove', this.onMove)
    c.removeEventListener('pointerup', this.onUp)
    c.removeEventListener('pointercancel', this.onUp)
    c.removeEventListener('wheel', this.onWheel)
  }

  private resize(wrap: HTMLElement) {
    const r = wrap.getBoundingClientRect()
    this.dpr = Math.min(window.devicePixelRatio || 1, 2)
    this.W = r.width
    this.H = r.height
    this.canvas.width = Math.round(this.W * this.dpr)
    this.canvas.height = Math.round(this.H * this.dpr)
    this.dirty = true
  }

  toWorld(sx: number, sy: number) {
    return { x: (sx - this.v.x) / this.v.k, y: (sy - this.v.y) / this.v.k }
  }

  zoomAt(sx: number, sy: number, f: number) {
    const v = this.v
    const nk = clamp(v.k * f, this.opts.minK, this.opts.maxK)
    const r = nk / v.k
    v.x = sx - (sx - v.x) * r
    v.y = sy - (sy - v.y) * r
    v.k = nk
    this.dirty = true
  }

  /** Fährt so hin, dass der Punkt oberhalb des Detail-Sheets (Handy) bzw. mittig liegt. */
  flyTo(wx: number, wy: number, k: number) {
    const kk = clamp(k, this.opts.minK, this.opts.maxK)
    this.tween = {
      from: { ...this.v },
      to: { k: kk, x: this.W / 2 - wx * kk, y: (this.W < 700 ? this.H * 0.32 : this.H * 0.5) - wy * kk },
      t0: performance.now(),
      ms: 650,
    }
  }

  /** Setzt die Kamera so, dass `b` in den Bildschirm passt (mit Rand `pad`). */
  fit(b: { x0: number; y0: number; x1: number; y1: number }, pad = 24) {
    const k = clamp(
      Math.min((this.W - pad * 2) / (b.x1 - b.x0), (this.H - pad * 2) / (b.y1 - b.y0)),
      this.opts.minK,
      this.opts.maxK,
    )
    this.v.k = k
    this.v.x = this.W / 2 - ((b.x0 + b.x1) / 2) * k
    this.v.y = this.H / 2 - ((b.y0 + b.y1) / 2) * k
    this.dirty = true
  }

  /** Einen Schritt der Kamerafahrt; true, wenn sich die Ansicht geändert hat. */
  step(): boolean {
    const tw = this.tween
    if (!tw) return false
    const p = clamp((performance.now() - tw.t0) / tw.ms, 0, 1)
    const e = p < 0.5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2
    this.v.k = tw.from.k * Math.pow(tw.to.k / tw.from.k, e)
    this.v.x = tw.from.x + (tw.to.x - tw.from.x) * e
    this.v.y = tw.from.y + (tw.to.y - tw.from.y) * e
    if (p >= 1) this.tween = null
    this.dirty = true
    return true
  }

  private onDown = (e: PointerEvent) => {
    this.canvas.setPointerCapture(e.pointerId)
    this.ptrs.set(e.pointerId, { x: e.clientX, y: e.clientY })
    this.moved = 0
    this.multi = this.ptrs.size > 1
    this.tween = null
  }

  private onMove = (e: PointerEvent) => {
    const p = this.ptrs.get(e.pointerId)
    if (!p) return
    const rect = this.canvas.getBoundingClientRect()
    if (this.ptrs.size === 1) {
      const dx = e.clientX - p.x
      const dy = e.clientY - p.y
      this.moved += Math.abs(dx) + Math.abs(dy)
      if (this.moved > 4) {
        this.v.x += dx
        this.v.y += dy
        this.dirty = true
      }
    } else if (this.ptrs.size === 2) {
      const other = [...this.ptrs.entries()].find(([id]) => id !== e.pointerId)?.[1]
      if (other) {
        const d0 = Math.hypot(p.x - other.x, p.y - other.y)
        const d1 = Math.hypot(e.clientX - other.x, e.clientY - other.y)
        if (d0 > 0) this.zoomAt((e.clientX + other.x) / 2 - rect.left, (e.clientY + other.y) / 2 - rect.top, d1 / d0)
        this.moved += 10
      }
    }
    p.x = e.clientX
    p.y = e.clientY
  }

  private onUp = (e: PointerEvent) => {
    if (!this.ptrs.has(e.pointerId)) return
    const single = this.ptrs.size === 1 && !this.multi
    this.ptrs.delete(e.pointerId)
    if (this.ptrs.size === 0) {
      if (single && this.moved <= 6 && e.type === 'pointerup') {
        const rect = this.canvas.getBoundingClientRect()
        const sx = e.clientX - rect.left
        const sy = e.clientY - rect.top
        this.opts.onTap(this.toWorld(sx, sy), sx, sy)
      }
      this.multi = false
    }
  }

  private onWheel = (e: WheelEvent) => {
    e.preventDefault()
    const rect = this.canvas.getBoundingClientRect()
    this.tween = null
    this.zoomAt(e.clientX - rect.left, e.clientY - rect.top, Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015)))
  }
}
