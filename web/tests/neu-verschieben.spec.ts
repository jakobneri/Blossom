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
  await expect(page.getByRole('dialog').getByRole('heading')).toContainText('Fahrzeugschein und Versicherung')
  await expect(page.getByRole('dialog')).toContainText('Liegt jetzt in Auto')
  await page.getByLabel('Thema suchen oder neu anlegen').fill('Reisen')
  await page.getByLabel('Thema suchen oder neu anlegen').press('Enter')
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

async function drag(page: Page, from: ReturnType<Page['locator']>, to: ReturnType<Page['locator']>) {
  const a = (await from.boundingBox())!
  const b = (await to.boundingBox())!
  await page.mouse.move(a.x + 20, a.y + 20)
  await page.mouse.down()
  await page.mouse.move(a.x + 40, a.y + 40, { steps: 3 })
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 8 })
  return async () => page.mouse.up()
}

test('drag an entry onto a topic of the same field', async ({ page }) => {
  await start(page)
  await page.locator('.themen').getByRole('button', { name: /Auto/ }).click()
  const card = page.locator('.karte').first()
  const title = (await card.locator('b').textContent())!
  const drop = await drag(page, card, page.locator('.themen').getByRole('button', { name: /Reisen/ }))
  await expect(page.locator('.ghost')).toContainText('nach Reisen')
  await drop()
  await expect(page.getByRole('status')).toContainText('Liegt jetzt in Reisen.')
  await page.locator('.themen').getByRole('button', { name: /Reisen/ }).click()
  await expect(page.locator('.karte', { hasText: title.replace(/[.:]$/, '') })).toHaveCount(1)
})

test('drag an entry onto another field in the fan opens the target choice there', async ({ page }) => {
  await start(page)
  const card = page.locator('.karte').first()
  const fan = page.getByRole('button', { name: 'Netzwerk' })
  const drop = await drag(page, card, fan)
  await expect(page.locator('.ghost')).toContainText('nach Netzwerk')
  await drop()
  await expect(page.getByRole('dialog')).toBeVisible()
  await expect(page.getByRole('button', { name: /^Netzwerk/, expanded: true })).toBeVisible()
})

test('drag a topic onto another topic asks before merging', async ({ page }) => {
  await start(page)
  const drop = await drag(page, page.locator('.themen').getByRole('button', { name: /Verkehr/ }), page.locator('.themen').getByRole('button', { name: /Auto/ }))
  await drop()
  await expect(page.getByRole('alertdialog')).toContainText('„Verkehr“ mit „Auto“ zusammenlegen?')
  await page.getByRole('alertdialog').getByRole('button', { name: 'Zusammenlegen' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Auto' })).toBeVisible()
  await expect(page.locator('.themen').getByRole('button', { name: /Verkehr/ })).toHaveCount(0)
})

test('touch: a long press starts the drag, a quick move scrolls instead', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await start(page)
  await page.locator('.themen').getByRole('button', { name: /Auto/ }).click()
  const card = (await page.locator('.karte').first().boundingBox())!
  const target = (await page.locator('.themen').getByRole('button', { name: /Reisen/ }).boundingBox())!
  const fire = (type: string, x: number, y: number, on = false) =>
    page.evaluate(([t, px, py, onCard]) => {
      const el = onCard ? document.querySelector('.karte') : window
      el!.dispatchEvent(new PointerEvent(t as string, { pointerId: 7, pointerType: 'touch', clientX: px as number, clientY: py as number, bubbles: true, button: 0, isPrimary: true }))
    }, [type, x, y, on] as const)
  // Schnell wegwischen: kein Ziehen.
  await fire('pointerdown', card.x + 30, card.y + 30, true)
  await fire('pointermove', card.x + 30, card.y + 80)
  await page.waitForTimeout(600)
  await expect(page.locator('.ghost')).toHaveCount(0)
  await fire('pointerup', card.x + 30, card.y + 80)
  // Halten, dann bewegen und loslassen.
  await fire('pointerdown', card.x + 30, card.y + 30, true)
  await page.waitForTimeout(600)
  await expect(page.locator('.ghost')).toBeVisible()
  await fire('pointermove', target.x + target.width / 2, target.y + target.height / 2)
  await expect(page.locator('.ghost')).toContainText('nach Reisen')
  await fire('pointerup', target.x + target.width / 2, target.y + target.height / 2)
  await expect(page.getByRole('status')).toContainText('Liegt jetzt in Reisen.')
})

for (const [name, viewport] of [['desktop', { width: 1280, height: 800 }], ['phone', { width: 390, height: 844 }]] as const) {
  test(`${name}: an entry moves from its field into another field by tapping a topic, then undo`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await start(page)
    await page.getByRole('button', { name: /Fahrzeugschein/ }).first().click()
    await page.getByRole('button', { name: 'Verschieben' }).click()
    const dialog = page.getByRole('dialog')
    await expect(dialog).toBeVisible()
    await dialog.getByRole('button', { name: /^Netzwerk/ }).click()
    await dialog.getByRole('button', { name: 'Tunnel' }).click()
    await expect(page.locator('.weg')).toContainText('Netzwerk')
    await expect(page.locator('.weg')).toContainText('Tunnel')
    await expect(page.getByRole('status')).toContainText('Liegt jetzt hier.')
    await page.getByRole('button', { name: 'Rückgängig' }).click()
    await expect(page.locator('.weg')).toContainText('Privat')
  })
}
