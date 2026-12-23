import { expect, test, type Page } from '@playwright/test'

async function open(page: Page) {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  await expect(page.locator('.punkt')).toBeVisible()
}

async function search(page: Page, value: string) {
  await open(page)
  await page.locator('.punkt').click()
  await expect(page.locator('.leiste textarea')).toBeFocused()
  await page.keyboard.type(value)
}

for (const [name, viewport] of [['desktop', { width: 1280, height: 800 }], ['phone', { width: 390, height: 844 }]] as const) {
  test(`${name}: a command in a hit is copied by a tap`, async ({ page, context }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write'])
    await page.setViewportSize(viewport)
    await search(page, 'container')
    const command = page.locator('.zeile .code', { hasText: 'docker compose pull' })
    await command.click()
    await expect(command).toHaveAttribute('data-done', 'kopiert')
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('docker compose pull')
    await expect(command).not.toHaveAttribute('data-done')
    await expect(page.locator('.leiste')).toBeVisible()
  })

  test(`${name}: unassigned entries are listed, several can be moved at once and undone`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await open(page)
    await page.getByRole('button', { name: '3 nicht zugeordnet' }).click()
    await expect(page.getByRole('heading', { level: 1, name: 'Nicht zugeordnet' })).toBeVisible()
    await page.getByRole('button', { name: 'Alle Vorschläge übernehmen' }).click()
    await expect(page.getByRole('status')).toContainText('2 Einträge zugeordnet.')
    await expect(page.locator('.lose-liste li')).toHaveCount(1)
    await page.getByRole('button', { name: 'Rückgängig' }).click()
    await expect(page.locator('.lose-liste li')).toHaveCount(3)

    await page.getByRole('checkbox').nth(0).check()
    await page.getByRole('checkbox').nth(2).check()
    await page.getByRole('button', { name: 'Zuordnen, wohin?' }).first().click()
    await expect(page.getByRole('dialog').getByRole('heading')).toHaveText('Wohin mit 2 Einträgen?')
    await page.getByLabel('Thema suchen oder neu anlegen').fill('tunnel')
    await page.getByLabel('Thema suchen oder neu anlegen').press('Enter')
    await expect(page.getByRole('heading', { level: 1, name: 'Tunnel' })).toBeVisible()
    await expect(page.getByRole('status')).toContainText('Alle 2 liegen jetzt hier.')
    // Zurück führt in die Liste mit dem Rest.
    await page.keyboard.press('Escape')
    await expect(page.locator('.lose-liste li')).toHaveCount(1)
  })
}

test('the hint disappears with the last unassigned entry', async ({ page }) => {
  await open(page)
  await page.locator('.hinweis').click()
  await page.getByRole('button', { name: 'Alle auswählen' }).click()
  await page.getByRole('button', { name: 'Zuordnen, wohin?' }).first().click()
  await page.getByLabel('Thema suchen oder neu anlegen').fill('Tunnel')
  await page.getByRole('dialog').getByRole('button', { name: 'Tunnel' }).click()
  await expect(page.getByRole('status')).toContainText('Alle 3 liegen jetzt hier.')
  await page.keyboard.press('Escape')
  await expect(page.locator('.stat')).toHaveText('Alles zugeordnet.')
  await page.keyboard.press('Escape')
  await expect(page.locator('.punkt')).toBeVisible()
  await expect(page.locator('.hinweis')).toHaveCount(0)
})

test('hits without a field have their own group and open', async ({ page }) => {
  await search(page, 'ersatzkanal')
  const group = page.getByRole('group', { name: 'Nicht zugeordnet' })
  await group.getByRole('button', { name: 'Ersatzkanal für das Funknetz' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Ersatzkanal für das Funknetz' })).toBeVisible()
  await page.getByRole('button', { name: 'in Funknetz' }).click()
  await expect(page.locator('.weg')).toContainText('Netzwerk')
  await expect(page.getByRole('status')).toContainText('Liegt jetzt hier.')
})

test('code hits: one opens its page, the rest is a list', async ({ page }) => {
  await search(page, 'Lager')
  const group = page.getByRole('group', { name: 'Code' })
  await group.getByRole('button', { name: 'Lager::lesen' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Lager::lesen' })).toBeVisible()
  // Zurück in der Suche steht das Getippte noch da.
  await page.keyboard.press('Escape')
  await expect(page.locator('.leiste textarea')).toHaveValue('Lager')
  await page.getByRole('group', { name: 'Code' }).getByRole('button', { name: /mehr/ }).click()
  await expect(page.locator('.neu-code-stelle')).toHaveCount(4)
  await page.locator('.neu-code-stelle').first().click()
  await expect(page.getByRole('heading', { level: 1, name: 'Lager' })).toBeVisible()
})
