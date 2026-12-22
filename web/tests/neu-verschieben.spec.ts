import { expect, test, type Page } from '@playwright/test'

async function start(page: Page) {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  await page.getByRole('button', { name: 'Privat' }).first().click()
  await expect(page.getByRole('heading', { level: 1, name: 'Privat' })).toBeVisible()
}

test('move one entry from its page', async ({ page }) => {
  await start(page)
  await page.getByRole('button', { name: /Fahrzeugschein/ }).first().click()
  await page.getByRole('button', { name: 'Verschieben' }).click()
  await expect(page.locator('.frage')).toContainText('Fahrzeugschein und Versicherung')
  await page.keyboard.type('Reisen')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('heading', { level: 1, name: 'Fahrzeugschein und Versicherung' })).toBeVisible()
  await expect(page.locator('.weg')).toContainText('Reisen')
  await expect(page.getByRole('status')).toContainText('Liegt jetzt hier.')
})

test('select several entries and move them together', async ({ page }) => {
  await start(page)
  await page.locator('.themen').getByRole('button', { name: /Auto/ }).click()
  await page.getByRole('button', { name: 'Auswählen' }).click()
  await expect(page.getByRole('button', { name: 'Verschieben' })).toBeDisabled()
  await page.locator('.karte').nth(0).click()
  await page.locator('.karte').nth(1).click()
  await expect(page.getByRole('status').filter({ hasText: 'ausgewählt' })).toHaveText('2 ausgewählt')
  await page.getByRole('button', { name: 'Verschieben' }).click()
  await page.keyboard.type('Verkehr')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('status')).toContainText('Alle 2 liegen jetzt hier.')
})

test('create, rename and merge topics', async ({ page }) => {
  await start(page)
  await page.getByRole('button', { name: 'Thema anlegen' }).click()
  await page.getByPlaceholder('Name des Themas').fill('Winter')
  await page.getByRole('button', { name: 'Anlegen', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Winter' })).toBeVisible()

  await page.getByRole('button', { name: 'Umbenennen' }).click()
  await page.getByPlaceholder('Name des Themas').fill('Kälte')
  await page.getByRole('button', { name: 'Speichern', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Kälte' })).toBeVisible()

  // Ein Name, den es schon gibt, bietet das Zusammenführen an.
  await page.getByRole('button', { name: 'Umbenennen' }).click()
  await page.getByPlaceholder('Name des Themas').fill('Auto')
  await page.getByRole('button', { name: 'Speichern', exact: true }).click()
  await expect(page.getByText('Das Thema gibt es dort schon.')).toBeVisible()
  await page.getByRole('button', { name: /Zusammenführen mit „Auto“/ }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Auto' })).toBeVisible()
  await expect(page.locator('.themen').getByRole('button', { name: /Kälte/ })).toHaveCount(0)
})

test('move a topic to another field', async ({ page }) => {
  await start(page)
  await page.locator('.themen').getByRole('button', { name: /Verkehr/ }).click()
  await page.getByRole('button', { name: 'In anderes Feld' }).click()
  await page.getByRole('group', { name: 'Verschieben nach' }).getByRole('button', { name: 'Arbeit' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Verkehr' })).toBeVisible()
  await expect(page.locator('.weg')).toContainText('Arbeit')
})
