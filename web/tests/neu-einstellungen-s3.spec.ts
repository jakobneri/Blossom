import { expect, test } from '@playwright/test'

test('import: check a ZIP, then import it', async ({ page }) => {
  await page.goto('/neu/einstellungen/sichern?mock=1')
  await page.getByLabel('ZIP-Datei wählen').setInputFiles({ name: 'notizen.zip', mimeType: 'application/zip', buffer: Buffer.from('zip') })
  await page.getByRole('button', { name: 'Prüfen' }).click()
  await expect(page.getByText('Neu: 12, geändert: 0, unverändert: 0.')).toBeVisible()
  await page.getByRole('button', { name: 'Übernehmen' }).click()
  await expect(page.getByText('Übernommen.')).toBeVisible()
})

test('update: shows the new version and asks before updating', async ({ page }) => {
  await page.goto('/neu/einstellungen/server?mock=1')
  await expect(page.getByText('Version 0.0.1 ist verfügbar.')).toBeVisible()
  await page.getByRole('button', { name: 'Jetzt aktualisieren' }).click()
  await expect(page.getByText('Blossom startet dabei kurz neu.')).toBeVisible()
  await page.getByRole('button', { name: 'Abbrechen' }).click()
  await expect(page.getByText('Blossom startet dabei kurz neu.')).toHaveCount(0)
})

test('log of changes lists who changed what', async ({ page }) => {
  await page.goto('/neu/einstellungen/agenten?mock=1')
  await expect(page.getByText('knowledge.create')).toBeVisible()
  await expect(page.getByText('Du: settings.update')).toBeVisible()
})

test('language switch is found by search and stores the choice', async ({ page }) => {
  await page.goto('/neu/einstellungen?mock=1')
  await page.getByRole('searchbox').fill('sprache')
  await page.getByRole('radio', { name: 'Englisch' }).click()
  await page.waitForLoadState()
  expect(await page.evaluate(() => localStorage.getItem('blossom_locale'))).toBe('en')
})
