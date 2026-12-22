import { expect, test } from '@playwright/test'

test('settings: ten areas, change saves, fields can be added, search shows the control', async ({ page }) => {
  await page.goto('/neu/einstellungen?mock=1&felder=5')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Läuft.')
  await expect(page.locator('.overview > button')).toHaveCount(10)

  await page.goto('/neu/einstellungen/aussehen')
  await page.getByRole('radio', { name: 'dunkel', exact: true }).click()
  await expect(page.locator('.saveline')).toHaveText('Gespeichert.')
  await expect(page.locator('html')).toHaveAttribute('data-dark', '')

  await page.goto('/neu/einstellungen/felder')
  await expect(page.getByText('5 von 12 Feldern')).toBeVisible()
  await page.getByRole('button', { name: 'Neues Feld' }).click()
  await expect(page.getByText('6 von 12 Feldern')).toBeVisible()

  await page.goto('/neu/einstellungen')
  await page.getByRole('searchbox').fill('tempo')
  await expect(page.getByRole('slider', { name: 'Tempo' })).toBeVisible()
})
