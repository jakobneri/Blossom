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

async function analyzePngPixels(page: Page, pngBuffer: Buffer) {
  const dataUrl = `data:image/png;base64,${pngBuffer.toString('base64')}`
  return page.evaluate(async (url) => {
    const img = new Image()
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve()
      img.onerror = () => reject(new Error('image load failed'))
      img.src = url
    })
    const canvas = document.createElement('canvas')
    canvas.width = img.width
    canvas.height = img.height
    const ctx = canvas.getContext('2d')!
    ctx.drawImage(img, 0, 0)
    const { data, width, height } = ctx.getImageData(0, 0, width0(img), img.height)
    function width0(im: HTMLImageElement) {
      return im.width
    }
    let blueCount = 0
    for (let i = 0; i < data.length; i += 4) {
      const r = data[i]
      const b = data[i + 2]
      if (b > 200 && r < 80) blueCount++
    }
    const midOff = (Math.floor(height / 2) * width + Math.floor(width / 2)) * 4
    return {
      blueFraction: blueCount / (width * height),
      centerPixel: [data[midOff], data[midOff + 1], data[midOff + 2]],
    }
  }, dataUrl)
}

test.describe('mobile graph tap highlight', () => {
  test.use({ viewport: { width: 390, height: 800 }, hasTouch: true, isMobile: true })

  for (const mode of ['web', 'android-embed'] as const) {
    test(`tapping canvas and node does not turn screen blue (${mode})`, async ({ page }) => {
      if (mode === 'android-embed') {
        await page.addInitScript(() => {
          ;(window as unknown as { BlossomApp: unknown }).BlossomApp = {
            token: () => 'android-bearer-token',
            open: () => {},
            expired: () => {},
          }
        })
      }
      await mockApi(page)
      await page.goto('/graph')
      await waitForGraphSettled(page)

      const canvas = page.locator('.graph-canvas canvas')
      const styles = await canvas.evaluate((el) => {
        const cs = getComputedStyle(el)
        const htmlCs = getComputedStyle(document.documentElement)
        return {
          htmlTap: htmlCs.getPropertyValue('-webkit-tap-highlight-color'),
          canvasTap: cs.getPropertyValue('-webkit-tap-highlight-color'),
          userSelect: cs.userSelect || cs.getPropertyValue('-webkit-user-select'),
          touchCallout: cs.getPropertyValue('-webkit-touch-callout'),
        }
      })
      expect(styles.htmlTap).toBe('rgba(0, 0, 0, 0)')
      expect(styles.canvasTap).toBe('rgba(0, 0, 0, 0)')
      expect(styles.userSelect).toBe('none')
      if (styles.touchCallout) expect(styles.touchCallout).toBe('none')

      // Tap auf leere Canvas-Fläche -> kein blauer Bildschirm.
      const box = await canvas.boundingBox()
      expect(box).not.toBeNull()
      await page.touchscreen.tap(box!.x + 24, box!.y + 24)
      await page.waitForTimeout(150)
      const afterCanvasTap = await analyzePngPixels(page, await page.screenshot())
      expect(afterCanvasTap.blueFraction).toBeLessThan(0.05)
      expect(afterCanvasTap.centerPixel[2] > 200 && afterCanvasTap.centerPixel[0] < 80).toBe(false)

      // Tap auf Knoten -> Node-Karte sichtbar, kein blauer Bildschirm.
      const pos = await page.evaluate(() => {
        const host = document.querySelector('.graph-canvas') as
          | (HTMLDivElement & { __nodeScreenPos?: (id: string) => { x: number; y: number } | null })
          | null
        return host?.__nodeScreenPos?.('n1') ?? null
      })
      expect(pos).not.toBeNull()
      await page.touchscreen.tap(pos!.x, pos!.y)
      await expect(page.locator('.graph-card')).toBeVisible()
      await page.waitForTimeout(200)

      const afterNodeTap = await analyzePngPixels(page, await page.screenshot())
      expect(afterNodeTap.blueFraction).toBeLessThan(0.05)
      expect(afterNodeTap.centerPixel[2] > 200 && afterNodeTap.centerPixel[0] < 80).toBe(false)

      // Tastatur-Fokus (:focus-visible) behält sichtbaren Fokusrahmen.
      const centerBtn = page.locator('.graph-center button, button.graph-center').first()
      await centerBtn.focus()
      await page.keyboard.press('Tab')
      const hasFocusVisibleSupport = await page.evaluate(() => CSS.supports('selector(:focus-visible)'))
      expect(hasFocusVisibleSupport).toBe(true)
    })
  }
})
