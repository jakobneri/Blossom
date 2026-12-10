// Messung der Graph-Performance (docs/perf-graph.md). Nur mit BLOSSOM_PERF=1, damit die normale Suite schnell bleibt:
//   BLOSSOM_PERF=1 npx playwright test tests/perf-graph.spec.ts --trace off --reporter=list
// Setzt BLOSSOM_PERF_ASSERT=1 für die harten Grenzen (Idle-Frames).
import { expect, test, type Page } from '@playwright/test'
import { DEFAULT_VALUES } from '../src/settingsDefaults.ts'

const NOW = 1_800_000_000_000
const SESSION = {
  user_id: '01950000-0000-7000-8000-000000000001',
  email: 'jakob@example.com',
  name: 'Jakob',
  role: 'owner',
  csrf_token: 'mock-csrf',
  expires_at: 2_000_000_000_000,
}

function makeCodeGraph(n: number) {
  let seed = 42
  const rnd = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0
    return seed / 2 ** 32
  }
  const clusters = Math.max(4, Math.round(Math.sqrt(n) / 2))
  const kinds = ['file', 'function', 'function', 'function', 'class', 'struct'] as const
  const nodes = Array.from({ length: n }, (_, i) => ({
    id: `m${i % clusters}/f${i}.rs::sym${i}`,
    kind: kinds[i % kinds.length],
    label: `symbol_${i}`,
    source_file: `m${i % clusters}/f${i}.rs`,
    source_location: 'L1-L10',
    degree: 0,
    cluster: i % clusters,
  }))
  const edges: { src: string; dst: string; relation: string; confidence: string; weight: number }[] = []
  for (let i = 1; i < n; i++) {
    const j = Math.floor(rnd() * i)
    edges.push({ src: nodes[i].id, dst: nodes[j].id, relation: 'calls', confidence: 'EXTRACTED', weight: 1 })
    if (rnd() < 0.5) {
      const k = Math.floor(rnd() * i)
      edges.push({ src: nodes[i].id, dst: nodes[k].id, relation: 'imports', confidence: 'INFERRED', weight: 1 })
    }
  }
  return {
    graph: {
      id: 'cg-big',
      name: 'Big',
      repo_url: null,
      built_at_commit: 'abc1234',
      graphify_version: '0.3.2',
      entity_id: null,
      node_count: n,
      edge_count: edges.length,
      version: 1,
      created_at: NOW,
      updated_at: NOW,
      deleted_at: null,
    },
    nodes,
    edges,
    truncated: false,
    clusters: Array.from({ length: clusters }, (_, id) => ({ id, size: Math.ceil(n / clusters), label: `module ${id}`, center: id === 0 })),
  }
}

async function mock(page: Page, graph: ReturnType<typeof makeCodeGraph>) {
  await page.route('**/api/v1/**', (route) => {
    const path = new URL(route.request().url()).pathname
    if (path === '/api/v1/session') return route.fulfill({ json: SESSION })
    if (path === '/api/v1/health')
      return route.fulfill({
        json: { status: 'ok', version: 'test', uptime_secs: 1, embed_model: 'disabled', database: { ok: true } },
      })
    if (path === '/api/v1/settings')
      return route.fulfill({
        json: { toml: '', version: 0, updated_at: null, values: DEFAULT_VALUES, changed: [], warnings: [] },
      })
    if (path === '/api/v1/settings/schema') return route.fulfill({ json: { sections: [], fields: [] } })
    if (path === '/api/v1/code-graphs') return route.fulfill({ json: [graph.graph] })
    if (path === '/api/v1/code-graphs/cg-big/graph') return route.fulfill({ json: graph })
    if (path.startsWith('/api/v1/folders')) return route.fulfill({ json: path.endsWith('list') ? { path: '', folders: [], notes: [] } : [] })
    return route.fulfill({ status: 404, json: { error: 'not_found', message: path } })
  })
}

type Perf = { renders: number; samples: { totalMs: number; renderMs: number; billboardsMs: number; frameDeltaMs: number; raycastMs: number; workerMs: number }[]; meta: Record<string, number> }
const p95 = (xs: number[]) => (xs.length ? [...xs].sort((a, b) => a - b)[Math.min(xs.length - 1, Math.floor(xs.length * 0.95))] : 0)
const avg = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : 0)

for (const n of (process.env.BLOSSOM_PERF_SIZES ?? '1000,5000').split(',').map(Number)) {
  test(`perf code graph ${n} nodes`, async ({ page }) => {
    test.skip(!process.env.BLOSSOM_PERF, 'BLOSSOM_PERF=1 setzen')
    test.setTimeout(240_000)
    await page.setViewportSize({ width: 1280, height: 800 })
    await mock(page, makeCodeGraph(n))
    const t0 = Date.now()
    await page.goto('/code/cg-big' + (process.env.BLOSSOM_PERF_QUERY ?? ''))
    await expect(page.locator('.graph-canvas canvas')).toBeVisible({ timeout: 60_000 })
    await expect(page.locator('.graph-pill', { hasText: 'Layout' })).toBeHidden({ timeout: 180_000 })
    const settleMs = Date.now() - t0
    await page.waitForTimeout(1500)

    const read = () =>
      page.evaluate(() => {
        const host = document.querySelector('.graph-canvas') as (HTMLElement & { __perf?: () => unknown }) | null
        return host?.__perf?.() as unknown
      }) as Promise<Perf>

    // Idle: nach dem Settle dürfen im Stillstand praktisch keine Frames mehr gerendert werden.
    const idle0 = (await read()).renders
    await page.waitForTimeout(2000)
    const idleFrames = (await read()).renders - idle0

    // Orbit: 90 Mausbewegungen mit gedrückter Taste.
    const box = (await page.locator('.graph-canvas canvas').boundingBox())!
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await page.mouse.down()
    for (let i = 0; i < 90; i++) {
      await page.mouse.move(box.x + box.width / 2 + i * 3, box.y + box.height / 2 + Math.sin(i / 8) * 40)
      await page.waitForTimeout(16)
    }
    await page.mouse.up()
    const perf = await read()
    const s = perf.samples
    const row = {
      nodes: n,
      edges: perf.meta.edges,
      settle_s: +(settleMs / 1000).toFixed(1),
      idle_frames_2s: idleFrames,
      total_avg_ms: +avg(s.map((x) => x.totalMs)).toFixed(2),
      total_p95_ms: +p95(s.map((x) => x.totalMs)).toFixed(2),
      render_p95_ms: +p95(s.map((x) => x.renderMs)).toFixed(2),
      billboards_p95_ms: +p95(s.map((x) => x.billboardsMs)).toFixed(2),
      raycast_p95_ms: +p95(s.map((x) => x.raycastMs)).toFixed(2),
      worker_p95_ms: +p95(s.map((x) => x.workerMs)).toFixed(2),
      frame_delta_p95_ms: +p95(s.map((x) => x.frameDeltaMs)).toFixed(1),
      draw_calls: perf.meta.drawCalls,
    }
    console.log('PERF ' + JSON.stringify(row))
    if (process.env.BLOSSOM_PERF_ASSERT) expect(idleFrames).toBeLessThanOrEqual(3)
  })
}

// CPU-Profil (CDP) eines Hover-Moves auf großem Graph: BLOSSOM_PROFILE=<Knoten> npx playwright test tests/perf-graph.spec.ts -g profile
test('profile hover on big graph', async ({ page }) => {
  test.skip(!process.env.BLOSSOM_PROFILE, 'BLOSSOM_PROFILE=<Knoten> setzen')
  test.setTimeout(400_000)
  await page.setViewportSize({ width: 1280, height: 800 })
  await mock(page, makeCodeGraph(Number(process.env.BLOSSOM_PROFILE)))
  await page.goto('/code/cg-big')
  await expect(page.locator('.graph-canvas canvas')).toBeVisible({ timeout: 60_000 })
  await expect(page.locator('.graph-pill', { hasText: 'Layout' })).toBeHidden({ timeout: 300_000 })
  await page.waitForTimeout(1500)
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('Profiler.enable')
  await cdp.send('Profiler.start')
  const box = (await page.locator('.graph-canvas canvas').boundingBox())!
  const t = Date.now()
  await page.mouse.move(box.x + 400, box.y + 300)
  await page.mouse.down()
  for (let i = 0; i < 12; i++) await page.mouse.move(box.x + 400 + i * 6, box.y + 300 + i * 2)
  await page.mouse.up()
  await page.waitForTimeout(500)
  console.log('MOVE_MS ' + (Date.now() - t))
  const { profile } = await cdp.send('Profiler.stop')
  const self = new Map<number, number>()
  profile.samples!.forEach((id, i) => self.set(id, (self.get(id) ?? 0) + (profile.timeDeltas![i] ?? 0)))
  const agg = new Map<string, number>()
  for (const nd of profile.nodes) {
    const k = `${nd.callFrame.functionName || '(anon)'} ${nd.callFrame.url.split('/').pop()}:${nd.callFrame.lineNumber}`
    agg.set(k, (agg.get(k) ?? 0) + (self.get(nd.id) ?? 0))
  }
  console.log('TOP\n' + [...agg.entries()].sort((a, b) => b[1] - a[1]).slice(0, 12).map(([k, v]) => `${(v / 1000).toFixed(0)}ms ${k}`).join('\n'))
})

// Läuft in der normalen Suite: nach dem Settle rendert die Szene im Stillstand (fast) keine Frames mehr.
test('idle graph renders no frames after layout settled', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mock(page, makeCodeGraph(300))
  await page.goto('/code/cg-big')
  await expect(page.locator('.graph-canvas canvas')).toBeVisible({ timeout: 30_000 })
  await expect(page.locator('.graph-pill', { hasText: 'Layout' })).toBeHidden({ timeout: 30_000 })
  await page.waitForTimeout(1500)
  const renders = () =>
    page.evaluate(() => {
      const host = document.querySelector('.graph-canvas') as (HTMLElement & { __perf?: () => { renders: number } }) | null
      return host?.__perf?.().renders ?? -1
    })
  const before = await renders()
  expect(before).toBeGreaterThan(0)
  await page.waitForTimeout(2000)
  expect((await renders()) - before).toBeLessThanOrEqual(2)
})
