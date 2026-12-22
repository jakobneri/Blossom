import { expect, test } from '@playwright/test'

async function openFirstEntry(page: import('@playwright/test').Page) {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  await page.getByRole('button', { name: 'Privat' }).first().click()
  await page.getByRole('button', { name: /Fahrzeugschein und Versicherung/ }).first().click()
  await expect(page.getByRole('heading', { level: 1, name: 'Fahrzeugschein und Versicherung' })).toBeVisible()
}

test('edit an entry in place, then see the new text', async ({ page }) => {
  await openFirstEntry(page)
  await page.getByRole('button', { name: 'Ändern' }).click()
  await page.getByLabel('Titel').fill('Fahrzeugschein früh prüfen')
  await page.getByRole('textbox', { name: 'Text' }).fill('Neuer Text mit **Betonung**.')
  await page.getByRole('tab', { name: 'Vorschau' }).click()
  await expect(page.locator('.vorschau strong, .vorschau b').first()).toHaveText('Betonung')
  await page.getByRole('button', { name: 'Speichern', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Fahrzeugschein früh prüfen' })).toBeVisible()
  await expect(page.getByText('Neuer Text mit')).toBeVisible()
})

test('Escape in the editor cancels and keeps the page', async ({ page }) => {
  await openFirstEntry(page)
  await page.getByRole('button', { name: 'Ändern' }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByLabel('Titel')).toHaveCount(0)
  await expect(page.getByRole('heading', { level: 1, name: 'Fahrzeugschein und Versicherung' })).toBeVisible()
})

test('lock and unlock, earlier versions can be restored', async ({ page }) => {
  await openFirstEntry(page)
  await page.getByRole('button', { name: 'Sperren' }).click()
  await expect(page.getByText(/Gesperrt: Agenten/)).toBeVisible()
  await page.getByRole('button', { name: 'Sperre aufheben' }).click()
  await expect(page.getByText(/Gesperrt: Agenten/)).toHaveCount(0)
  await page.getByRole('button', { name: 'Ändern' }).click()
  await page.getByLabel('Titel').fill('Anderer Titel')
  await page.getByRole('button', { name: 'Speichern', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Anderer Titel' })).toBeVisible()
  await page.getByRole('button', { name: 'Frühere Fassungen' }).click()
  await page.locator('.fassungen summary').first().click()
  await page.getByRole('button', { name: 'Zurückholen' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Fahrzeugschein und Versicherung' })).toBeVisible()
})

test('saving over a newer version asks what to do, then saves my version', async ({ page }) => {
  await openFirstEntry(page)
  await page.getByRole('button', { name: 'Ändern' }).click()
  await page.getByLabel('Titel').fill('Mein Titel')
  // Eine Änderung von woanders: Sperren zählt `version` hoch.
  await page.getByRole('button', { name: 'Sperren' }).click()
  await expect(page.getByText(/Gesperrt: Agenten/)).toBeVisible()
  await page.getByRole('button', { name: 'Speichern', exact: true }).click()
  await expect(page.getByText('Dieser Eintrag wurde inzwischen geändert.')).toBeVisible()
  await page.getByRole('button', { name: 'Meine Fassung speichern' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Mein Titel' })).toBeVisible()
})
