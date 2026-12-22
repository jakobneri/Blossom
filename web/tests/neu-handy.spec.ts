import { expect, test, type Page } from '@playwright/test'

/** Tut so, als ginge eine Bildschirmtastatur auf. */
const keyboard = (page: Page, height: number) =>
  page.evaluate((h) => {
    Object.defineProperty(visualViewport, 'height', { value: innerHeight - h, configurable: true })
    visualViewport!.dispatchEvent(new Event('resize'))
  }, height)

const box = async (page: Page, selector: string) => (await page.locator(selector).first().boundingBox())!

test.use({ viewport: { width: 390, height: 844 } })

test('the bar sits at the bottom, above the keyboard once it opens', async ({ page }) => {
  await page.goto('/neu?mock=1&felder=5')
  await page.locator('.punkt').click()
  await expect.poll(async () => { const b = await box(page, '.leiste'); return Math.round(844 - b.y - b.height) }).toBeLessThan(16)
  await keyboard(page, 320)
  await expect.poll(async () => { const b = await box(page, '.leiste'); return Math.round(b.y + b.height) }).toBeLessThan(524)
  await page.keyboard.type('Server')
  await expect(page.locator('.zeile').first()).toBeVisible()
  const bar = await box(page, '.leiste')
  for (const row of await page.locator('.zeile').all()) {
    const b = (await row.boundingBox())!
    expect(b.y + b.height).toBeLessThan(bar.y + 4)
  }
  await keyboard(page, 0)
  await expect.poll(async () => { const b = await box(page, '.leiste'); return Math.round(844 - b.y - b.height) }).toBeLessThan(16)
})

test('names in the fan stay clear of the dot', async ({ page }) => {
  await page.goto('/neu?mock=1&felder=8')
  await page.getByRole('button', { name: /^Netzwerk/ }).first().click()
  await expect(page.locator('.kopf h1')).toBeVisible()
  await page.waitForTimeout(900)
  const dot = await box(page, '.punkt')
  for (const name of await page.locator('.name').all()) {
    if ((await name.evaluate((el) => Number(getComputedStyle(el).opacity))) < 0.5) continue
    const b = (await name.boundingBox())!
    expect(b.x + b.width <= dot.x || b.x >= dot.x + dot.width).toBe(true)
  }
})

test('evening: light text on dark fields, a light dot', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 22))
  await page.goto('/neu?mock=1&felder=5')
  await page.getByRole('button', { name: /^Netzwerk/ }).first().click()
  await expect(page.locator('.kopf h1')).toHaveCSS('color', 'rgb(255, 255, 255)')
  await expect(page.locator('.punkt')).toHaveCSS('background-color', 'rgb(244, 241, 234)')
  await expect(page.locator('.karte.neu > span').first()).toHaveCSS('color', 'rgb(0, 0, 0)')
  await expect(page.locator('.karte.neu > span').first()).toHaveCSS('background-color', 'rgb(244, 241, 234)')
})
