import { expect, test, type Page } from '@playwright/test'

const start = async (page: Page, width = 1440, height = 900) => {
  await page.setViewportSize({ width, height })
  await page.goto('/neu?mock=1&felder=5')
  await page.getByRole('button', { name: /^Netzwerk/ }).first().click()
  await expect(page.locator('.kopf h1')).toHaveText('Netzwerk')
}

const px = (page: Page, selector: string, property: string) =>
  page.locator(selector).first().evaluate((el, name) => parseFloat(getComputedStyle(el).getPropertyValue(name)), property)

test('field page: number words, sizes of the design, newest first', async ({ page }) => {
  await start(page)
  await expect(page.locator('.stat')).toHaveText(/^\d+ Einträge, zwei neu\.$/)
  expect(await px(page, '.karte.gross', 'font-size')).toBeCloseTo(37, 0)
  expect(await px(page, '.karte.mittel', 'font-size')).toBeCloseTo(23, 0)
  expect(await px(page, '.themen button', 'font-size')).toBeCloseTo(29, 0)
  await page.locator('.themen').getByRole('button', { name: /^Funknetz/ }).click()
  await expect(page.locator('.stat')).toHaveText('1 Eintrag, alles gelesen.')
})

test('entry page: steps in the sizes of the design, a tap copies the command', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await start(page)
  await page.getByRole('button', { name: /^Container aktualisieren/ }).click()
  await expect(page.locator('.schritte li')).toHaveCount(3)
  expect(await px(page, '.lead', 'font-size')).toBeCloseTo(26, 0)
  expect(await px(page, '.schritte li', 'font-size')).toBeCloseTo(24, 0)
  expect(await px(page, '.schritte li > b', 'font-size')).toBeCloseTo(42, 0)
  expect(await px(page, '.schritte .befehl', 'font-size')).toBeCloseTo(20, 0)
  const command = page.locator('.befehl').first()
  const before = await command.boundingBox()
  await command.click()
  await expect(command).toHaveAttribute('data-done', 'kopiert')
  expect(await command.boundingBox()).toEqual(before)
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('docker compose pull')
})

test('replaced entry: last and struck through, both sides link to each other', async ({ page }) => {
  await start(page)
  await page.locator('.themen').getByRole('button', { name: /^Sicherung/ }).click()
  const old = page.locator('.karte').last()
  await expect(old).toHaveClass(/alt/)
  await expect(old).toContainText('Gilt nicht mehr.')
  await old.click()
  await expect(page.locator('h1')).toHaveCSS('text-decoration-line', 'line-through')
  await expect(page.locator('.ersetzt')).toHaveText('Ersetzt durch „Nächtliche Sicherung“.')
  await page.locator('.ersetzt').getByRole('button').click()
  await expect(page.locator('h1')).toHaveText('Nächtliche Sicherung')
  await expect(page.locator('.rand')).toContainText('Ersetzt „Sicherung von Hand“.')
  await expect(page.locator('.rand').getByRole('button', { name: 'Sicherung von Hand' })).toHaveCount(1)
})

test('phone: no status line, nothing wider than the window', async ({ page }) => {
  await start(page, 390, 844)
  await expect(page.locator('.stat')).toBeHidden()
  await page.getByRole('button', { name: /^Container aktualisieren/ }).click()
  await expect(page.locator('.schritte li')).toHaveCount(3)
  expect(await page.locator('.seite').evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0)
})
