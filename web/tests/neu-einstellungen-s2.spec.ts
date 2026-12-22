import { expect, test } from '@playwright/test'

test('search for "backup" shows the schedule control', async ({ page }) => {
  await page.goto('/neu/einstellungen?mock=1')
  await page.getByRole('searchbox').fill('backup')
  await expect(page.getByRole('radio', { name: 'täglich' })).toBeVisible()
  await page.getByRole('radio', { name: 'wöchentlich' }).click()
  await expect(page.getByRole('radio', { name: 'wöchentlich' })).toHaveAttribute('aria-checked', 'true')
})

test('maintenance: a duplicate can be resolved', async ({ page }) => {
  await page.goto('/neu/einstellungen/pflege?mock=1')
  await expect(page.getByText('Mögliche Duplikate: 1')).toBeVisible()
  await page.getByRole('button', { name: 'Linken behalten' }).click()
  await expect(page.getByText('Mögliche Duplikate')).toHaveCount(0)
})

test('team: invite and remove a member', async ({ page }) => {
  await page.goto('/neu/einstellungen/team?mock=1')
  await page.getByLabel('E-Mail-Adresse').fill('neu@example.org')
  await page.getByRole('button', { name: 'Einladen' }).click()
  await expect(page.getByText('neu@example.org')).toBeVisible()
  await page.getByRole('button', { name: 'entfernen' }).last().click()
  await expect(page.getByText('neu@example.org')).toHaveCount(0)
})

test('overview shows statistics as sentences', async ({ page }) => {
  await page.goto('/neu/einstellungen?mock=1')
  await expect(page.locator('.stats')).toContainText('182 Einträge')
})
