import { expect, test, type Page } from '@playwright/test'

async function start(page: Page, value: string) {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  await page.locator('.punkt').click()
  await expect(page.locator('.leiste textarea')).toBeFocused()
  await page.keyboard.type(value)
}

const NOTE = 'Kanal wechseln: im Funknetz ist es abends voll'

for (const [name, viewport] of [['desktop', { width: 1280, height: 800 }], ['phone', { width: 390, height: 844 }]] as const) {
  test(`${name}: a sentence is saved in the suggested topic, then moved and undone`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await start(page, NOTE)
    await expect(page.locator('.zeile .aim')).toHaveText('Funknetz')
    await page.getByRole('button', { name: 'in Funknetz speichern' }).click()
    await expect(page.getByRole('heading', { level: 1, name: 'Netzwerk' })).toBeVisible()
    await expect(page.getByRole('status')).toContainText('Gespeichert in Funknetz.')
    await expect(page.locator('.karte').first()).toContainText('Kanal wechseln')

    await page.getByRole('status').getByRole('button', { name: 'woanders' }).click()
    await expect(page.getByRole('dialog').getByRole('heading')).toHaveText('Wohin mit Kanal wechseln?')
    await page.getByLabel('Thema suchen oder neu anlegen').fill('sich')
    await page.getByLabel('Thema suchen oder neu anlegen').press('Enter')
    await expect(page.getByRole('heading', { level: 1, name: 'Kanal wechseln' })).toBeVisible()
    await expect(page.locator('.weg')).toContainText('Sicherung')
    await expect(page.getByRole('status')).toContainText('Liegt jetzt hier.')

    await page.getByRole('button', { name: 'Rückgängig' }).click()
    await expect(page.locator('.weg')).toContainText('Funknetz')
  })
}

test('elsewhere before saving: another field, a new topic', async ({ page }) => {
  await start(page, NOTE)
  await page.getByRole('button', { name: 'woanders' }).click()
  await page.getByLabel('Thema suchen oder neu anlegen').fill('Büro')
  await page.getByRole('button', { name: 'Neu: „Büro“ in Arbeit' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Arbeit' })).toBeVisible()
  await expect(page.getByRole('status')).toContainText('Gespeichert in Büro.')
  // Zurück führt nicht wieder in die Zielwahl.
  await page.keyboard.press('Escape')
  await expect(page.locator('.leiste')).toHaveCount(0)
})

test('cancel returns to the text, a tap on a topic saves there', async ({ page }) => {
  await start(page, NOTE)
  await page.getByRole('button', { name: 'woanders' }).click()
  await page.getByRole('button', { name: 'Abbrechen' }).click()
  await expect(page.locator('.leiste textarea')).toHaveValue(NOTE)
  await page.locator('.zeile').getByRole('button', { name: 'Tunnel' }).click()
  await expect(page.getByRole('status')).toContainText('Gespeichert in Tunnel.')
})

test('without a suggestion the bar asks, later is possible', async ({ page }) => {
  await start(page, 'Xylofon: abends stimmen')
  await page.getByRole('button', { name: 'Speichern, wohin?' }).click()
  await page.getByRole('button', { name: 'später zuordnen' }).click()
  await expect(page.getByRole('button', { name: '4 nicht zugeordnet' })).toBeVisible()
})

test('a short word opens the best hit with Enter', async ({ page }) => {
  await start(page, 'winterreifen')
  await expect(page.locator('.fluss mark').first()).toBeVisible()
  await expect(page.getByRole('button', { name: 'Speichern', exact: true })).toBeVisible()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('heading', { level: 1, name: 'Winterreifen wechseln' })).toBeVisible()
})

test('a rule can be added after moving', async ({ page }) => {
  await start(page, NOTE)
  await page.getByRole('button', { name: 'in Funknetz speichern' }).click()
  await page.getByRole('status').getByRole('button').first().click()
  await page.getByRole('button', { name: /Alles mit „.+“ immer hierher/ }).click()
  await expect(page.getByRole('status')).toContainText('kommt ab jetzt hierher.')
})
