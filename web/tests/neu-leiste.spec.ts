import { expect, test, type Page } from '@playwright/test'

/** Tut so, als ginge eine Bildschirmtastatur auf. */
const keyboard = (page: Page, height: number) =>
  page.evaluate((h) => {
    Object.defineProperty(visualViewport, 'height', { value: innerHeight - h, configurable: true })
    visualViewport!.dispatchEvent(new Event('resize'))
  }, height)

async function openEntry(page: Page) {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  await page.getByRole('button', { name: 'Privat' }).first().click()
  await page.getByRole('button', { name: /Fahrzeugschein und Versicherung/ }).first().click()
  await expect(page.getByRole('heading', { level: 1, name: 'Fahrzeugschein und Versicherung' })).toBeVisible()
}

/** Die Leiste ist sichtbar, liegt oben auf und endet am unteren Rand (oder über der Tastatur). */
async function expectBarAtBottom(page: Page, selector: string, covered: number) {
  const bar = page.locator(selector)
  await expect(bar).toBeVisible()
  await expect.poll(async () => {
    const b = (await bar.boundingBox())!
    return Math.round(page.viewportSize()!.height - covered - (b.y + b.height))
  }).toBeLessThan(2)
  // Das Element in der Mitte des ersten Knopfs ist der Knopf selbst: nichts liegt darüber.
  const first = bar.locator('button').first()
  const hit = await first.evaluate((el) => {
    const r = el.getBoundingClientRect()
    return el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))
  })
  expect(hit).toBe(true)
}

test.describe('phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true })

  test('entry: round buttons stay fixed at the bottom', async ({ page }) => {
    await openEntry(page)
    await expectBarAtBottom(page, '.runde.unten', 0)
    await expect(page.locator('.runde.unten button')).toHaveCount(3)
    await page.locator('.seite').evaluate((el) => el.scrollBy(0, 400))
    await expectBarAtBottom(page, '.runde.unten', 0)
  })

  test('editor: save and cancel stay at the bottom, also with the keyboard open', async ({ page }) => {
    await openEntry(page)
    await page.getByRole('button', { name: 'Ändern' }).click()
    await expectBarAtBottom(page, '.runde.unten', 0)
    await page.getByLabel('Titel').focus()
    await keyboard(page, 320)
    await expectBarAtBottom(page, '.runde.unten', 320)
    await keyboard(page, 0)
    await expectBarAtBottom(page, '.runde.unten', 0)
  })
})

test.describe('desktop', () => {
  test.use({ viewport: { width: 1280, height: 800 } })

  test('entry: round buttons sit in the side column, not fixed', async ({ page }) => {
    await openEntry(page)
    await expect(page.locator('.runde.unten')).toHaveCount(0)
    await expect(page.locator('.rand .runde button')).toHaveCount(3)
    await expect(page.getByRole('button', { name: 'Ändern' })).toHaveAttribute('title', 'Ändern')
  })
})
