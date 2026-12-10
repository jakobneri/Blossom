import { expect, test, type Page } from '@playwright/test'
import { DEFAULT_VALUES } from '../src/settingsDefaults.ts'

const MOCK_SESSION = {
  user_id: '01950000-0000-7000-8000-000000000001',
  email: 'jakob@example.com',
  name: 'Jakob',
  role: 'owner',
  csrf_token: 'mock-csrf',
  expires_at: 2_000_000_000_000,
}

const MOCK_GRAPH = {
  nodes: [
    { id: 'n1', kind: 'entity', label: 'Blossom', detail: 'Projekt', degree: 3, cluster: 0 },
    { id: 'n2', kind: 'note', label: 'Architektur', detail: 'Projekte/Blossom.md', degree: 2, cluster: 0 },
    { id: 'n3', kind: 'knowledge', label: 'WebGPU', detail: 'fact', degree: 1, cluster: 1 },
  ],
  edges: [
    { src: 'n1', dst: 'n2', relation: 'mentions', weight: 1.0 },
    { src: 'n2', dst: 'n3', relation: 'links_to', weight: 0.8 },
  ],
  truncated: false,
  clusters: [
    { id: 0, size: 2, label: 'Blossom', center: true },
    { id: 1, size: 1, label: 'Technik', center: false },
  ],
  root: 'n1',
}

async function mockApi(page: Page) {
  await page.route('**/api/v1/**', (route) => {
    const path = new URL(route.request().url()).pathname
    if (path === '/api/v1/session') return route.fulfill({ json: MOCK_SESSION })
    if (path === '/api/v1/health') {
      return route.fulfill({
        json: { status: 'ok', version: 'test', uptime_secs: 1, embed_model: 'disabled', database: { ok: true } },
      })
    }
    if (path === '/api/v1/settings') {
      return route.fulfill({
        json: { toml: '', version: 0, updated_at: null, values: DEFAULT_VALUES, changed: [], warnings: [] },
      })
    }
    if (path === '/api/v1/folders') return route.fulfill({ json: [] })
    if (path === '/api/v1/folders/list') return route.fulfill({ json: { path: '', folders: [], notes: [] } })
    if (path === '/api/v1/maintenance') {
      return route.fulfill({
        json: {
          possible_duplicates: { items: [], total: 0 },
          possible_conflicts: { items: [], total: 0 },
          expired: { items: [], total: 0 },
          orphan_entities: { items: [], total: 0 },
        },
      })
    }
    if (path === '/api/v1/graph') return route.fulfill({ json: MOCK_GRAPH })
    return route.fulfill({ status: 404, json: { error: 'not_found', message: path } })
  })
}

async function waitForGraphSettled(page: Page) {
  await expect(page.locator('.graph-canvas canvas')).toBeVisible({ timeout: 15_000 })
  await expect(page.locator('.graph-pill', { hasText: 'Layout' })).toBeHidden({ timeout: 15_000 })
  await page.waitForTimeout(900)
}

async function nodeScreenPos(page: Page, nodeId: string) {
  return page.evaluate((id) => {
    const host = document.querySelector('.graph-canvas') as
      | (HTMLDivElement & { __nodeScreenPos?: (nid: string) => { x: number; y: number } | null })
      | null
    return host?.__nodeScreenPos?.(id) ?? null
  }, nodeId)
}

test.describe('mobile graph bottom sheet', () => {
  test.use({ viewport: { width: 390, height: 800 }, hasTouch: true, isMobile: true })

  test('renders compact bottom sheet <= 28vh, keeps node above sheet, expands to <= 60vh, closes on background tap', async ({
    page,
  }) => {
    await mockApi(page)
    await page.goto('/graph')
    await waitForGraphSettled(page)

    const initialPos = await nodeScreenPos(page, 'n1')
    expect(initialPos).not.toBeNull()
    await page.touchscreen.tap(initialPos!.x, initialPos!.y)

    const sheet = page.locator('.graph-card')
    await expect(sheet).toBeVisible()
    await expect(sheet.locator('.graph-card-title')).toHaveText('Blossom')
    await expect(sheet.locator('.graph-sheet-open')).toBeVisible()

    // Kamera-Fokus-Animation (650 ms) abwarten.
    await page.waitForTimeout(850)

    const box = await sheet.boundingBox()
    expect(box).not.toBeNull()
    expect(box!.width).toBeGreaterThanOrEqual(389)
    expect(box!.y + box!.height).toBeGreaterThanOrEqual(798)
    expect(box!.height).toBeLessThanOrEqual(800 * 0.28 + 1)

    const focusedPos = await nodeScreenPos(page, 'n1')
    expect(focusedPos).not.toBeNull()
    expect(focusedPos!.y).toBeLessThan(box!.y - 20)
    expect(focusedPos!.y).toBeGreaterThan(40)

    // Kein horizontaler Overflow.
    const noOverflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)
    expect(noOverflow).toBe(true)

    // Aufziehen auf maximal 60vh.
    await sheet.locator('.graph-sheet-handle').click()
    await expect(sheet).toHaveAttribute('data-expanded', 'true')
    await page.waitForTimeout(250)
    const expandedBox = await sheet.boundingBox()
    expect(expandedBox).not.toBeNull()
    expect(expandedBox!.height).toBeLessThanOrEqual(800 * 0.6 + 1)
    expect(expandedBox!.height).toBeGreaterThanOrEqual(box!.height)

    // Wischen nach unten klappt ein und schließt bei weiterem Wisch nach unten.
    await page.evaluate(() => {
      const handle = document.querySelector('.graph-sheet-handle')!
      handle.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, clientY: 320 }))
      handle.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, clientY: 390 }))
    })
    await expect(sheet).toHaveAttribute('data-expanded', 'false')

    await page.evaluate(() => {
      const handle = document.querySelector('.graph-sheet-handle')!
      handle.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, clientY: 600 }))
      handle.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, clientY: 670 }))
    })
    await expect(sheet).toBeHidden()

    // Erneut antippen -> Sheet öffnet wieder kompakt; Tap auf leere Fläche schließt.
    await page.touchscreen.tap(focusedPos!.x, focusedPos!.y)
    await expect(sheet).toBeVisible()
    const canvasBox = await page.locator('.graph-canvas canvas').boundingBox()
    expect(canvasBox).not.toBeNull()
    await page.touchscreen.tap(canvasBox!.x + 24, canvasBox!.y + 24)
    await expect(sheet).toBeHidden()
  })
})

test('desktop graph card stays a compact corner overlay', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockApi(page)
  await page.goto('/graph')
  await waitForGraphSettled(page)

  const pos = await nodeScreenPos(page, 'n1')
  expect(pos).not.toBeNull()
  await page.mouse.click(pos!.x, pos!.y)

  const card = page.locator('.graph-card')
  await expect(card).toBeVisible()
  const box = await card.boundingBox()
  expect(box).not.toBeNull()
  expect(box!.width).toBeLessThanOrEqual(340)
  expect(box!.x).toBeGreaterThan(800)
})
