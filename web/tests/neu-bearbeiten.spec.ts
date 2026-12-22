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
  await page.getByRole('button', { name: 'Wiederherstellen' }).click()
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

test('delete asks first, the entry lands in the trash and can be restored', async ({ page }) => {
  await openFirstEntry(page)
  await page.getByRole('button', { name: "Löschen", exact: true }).click()
  await expect(page.getByText(/liegt danach im Papierkorb/)).toBeVisible()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Löschen' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Privat' })).toBeVisible()
  await expect(page.locator('.karte', { hasText: 'Fahrzeugschein' })).toHaveCount(0)

  await page.getByRole('link', { name: 'Papierkorb' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Papierkorb' })).toBeVisible()
  await expect(page.getByText('Fahrzeugschein und Versicherung')).toBeVisible()
  await page.getByRole('button', { name: 'Wiederherstellen' }).click()
  await expect(page.getByText('Der Papierkorb ist leer.')).toBeVisible()

  await page.getByRole('button', { name: 'Zurück zu den Feldern' }).click()
  await page.getByRole('button', { name: 'Privat' }).first().click()
  await expect(page.locator('.karte', { hasText: 'Fahrzeugschein' })).toHaveCount(1)
})

test('cancelling the delete question keeps the entry', async ({ page }) => {
  await openFirstEntry(page)
  await page.getByRole('button', { name: "Löschen", exact: true }).click()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('alertdialog')).toHaveCount(0)
  await expect(page.getByRole('heading', { level: 1, name: 'Fahrzeugschein und Versicherung' })).toBeVisible()
})

test('trash: delete for good asks first and then removes the entry', async ({ page }) => {
  await openFirstEntry(page)
  await page.getByRole('button', { name: 'Löschen', exact: true }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Löschen' }).click()
  await page.getByRole('link', { name: 'Papierkorb' }).click()
  await page.getByRole('button', { name: 'Endgültig löschen' }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Abbrechen' }).click()
  await expect(page.getByText('Fahrzeugschein und Versicherung')).toBeVisible()
  await page.getByRole('button', { name: 'Endgültig löschen' }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Endgültig löschen' }).click()
  await expect(page.getByText('Der Papierkorb ist leer.')).toBeVisible()
})
