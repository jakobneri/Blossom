import { expect, test, type Page } from '@playwright/test'

async function mockServer(page: Page) {
  await page.route('**/api/v1/**', (route) => {
    const path = new URL(route.request().url()).pathname.replace('/api/v1', '')
    if (path === '/session') return route.fulfill({ json: { csrf_token: 'test' } })
    if (path === '/settings') return route.fulfill({ json: { values: { ui: {} } } })
    return route.fulfill({ status: 404, json: { error: 'not_found', message: 'not found' } })
  })
}

test('without the new endpoints: error names action and reason', async ({ page }) => {
  await mockServer(page)
  await page.goto('/neu')
  await expect(page.getByRole('alert')).toHaveText('Laden fehlgeschlagen: nicht gefunden')
  await page.goto('/neu/gibt-es-nicht')
  await expect(page.getByRole('heading', { name: 'Seite nicht gefunden' })).toBeVisible()
})

test('mock data: 1 to 12 fields, day and evening', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  for (const count of [1, 5, 12]) {
    await page.goto(`/neu?mock=1&felder=${count}`)
    await expect(page.getByRole('heading', { level: 2 })).toHaveCount(count)
  }
  await expect(page.getByText('3 nicht zugeordnet')).toBeVisible()
  await expect(page.locator('html')).not.toHaveAttribute('data-dark')
  await page.clock.setFixedTime(new Date(2026, 0, 5, 22))
  await page.reload()
  await expect(page.locator('html')).toHaveAttribute('data-dark')
  const loaded = () =>
    page.evaluate(() =>
      [...document.fonts].filter((f) => f.status === 'loaded').map((f) => f.family.replaceAll('"', '')).sort(),
    )
  // Nur die eingestellten Schriften, und nur der Zeichensatz, der gebraucht wird.
  await expect.poll(loaded).toEqual(['Blossom Atkinson', 'Blossom Heros'])
})
