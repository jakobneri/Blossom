import { expect, test } from '@playwright/test'

test('field opens by name, closes with Escape; dot and unassigned hint are there', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  const name = page.getByRole('button', { name: 'Netzwerk' })
  await expect(name).toBeVisible()
  await expect(page.getByRole('button', { name: '3 nicht zugeordnet' })).toBeVisible()
  await name.focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('heading', { level: 1, name: 'Netzwerk' })).toBeVisible()
  await expect(page.getByRole('button', { name: '3 nicht zugeordnet' })).toBeHidden()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(0)
})

test('reduced motion: field is open at once', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.goto('/neu?mock=1&felder=8')
  await page.getByRole('button', { name: 'Arbeit' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Arbeit' })).toBeVisible()
})

test('dragging the dot far into a field opens it', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/neu?mock=1&felder=5')
  const dot = page.getByRole('button', { name: 'Suchen und speichern' })
  await expect(dot).toBeVisible()
  const box = (await dot.boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(1400, 880, { steps: 10 })
  await page.mouse.up()
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1)
})

test('open field: tapping another field in the fan switches to it', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  await page.getByRole('button', { name: 'Netzwerk' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Netzwerk' })).toBeVisible()
  await page.getByRole('button', { name: 'Arbeit' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Arbeit' })).toBeVisible()
})

test('topic shows entries, an entry opens, back returns', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  await page.getByRole('button', { name: 'Netzwerk' }).click()
  await page.locator('.seite').getByRole('button').nth(1).click()
  await expect(page.locator('.seite')).toContainText(/\S{3,}/)
  await page.goBack()
  await expect(page.getByRole('heading', { level: 1, name: 'Netzwerk' })).toBeVisible()
})

test('search: dot becomes a bar, hits show per field, Escape leaves', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  await page.locator('.punkt').click()
  const input = page.getByRole('textbox', { name: 'Suchen' })
  await expect(input).toBeFocused()
  await page.keyboard.type('server')
  await expect(page.locator('.fluss mark').first()).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.locator('.leiste')).toHaveCount(0)
})

test('typing on the start page opens the bar and keeps the order of the letters', async ({ page }) => {
  await page.goto('/neu?mock=1&felder=5')
  await expect(page.locator('.punkt')).toBeVisible()
  await page.keyboard.type('Server')
  await expect(page.locator('.leiste textarea')).toHaveValue('Server')
})

const dotAt = async (page: import('@playwright/test').Page) => {
  const r = (await page.locator('.punkt').boundingBox())!
  return [r.x + r.width / 2, r.y + r.height / 2] as const
}

test('dragging the dot out of an open field leads back to the start page', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/neu?mock=1&felder=5')
  await page.getByRole('button', { name: /^Netzwerk/ }).first().click()
  const heading = page.locator('.kopf h1')
  await expect(heading).toBeVisible()
  // Ein kleiner Ruck reicht nicht: Das Feld schnappt zurück.
  let [x, y] = await dotAt(page)
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x, y - 40, { steps: 4 })
  await expect(heading).toBeHidden()
  await page.mouse.up()
  await expect(heading).toBeVisible()
  await expect.poll(async () => Math.round((await dotAt(page))[1])).toBe(Math.round(y))
  ;[x, y] = await dotAt(page)
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x, y - 220, { steps: 6 })
  await page.mouse.up()
  await expect(page.locator('.seite')).toHaveCount(0)
  await expect(page.locator('.zeile.neu').first()).toBeVisible()
})

test('the name of a field travels exactly onto the heading of its page', async ({ page }) => {
  for (const [width, height] of [[1280, 800], [390, 844]]) {
    await page.setViewportSize({ width, height })
    await page.goto('/neu?mock=1&felder=5')
    await page.getByRole('button', { name: /^Netzwerk/ }).first().click()
    await expect(page.locator('.kopf h1')).toBeVisible()
    const name = (await page.locator('.name', { hasText: 'Netzwerk' }).boundingBox())!
    const heading = (await page.locator('.kopf h1').boundingBox())!
    expect(Math.abs(name.x - heading.x)).toBeLessThan(1)
    expect(Math.abs(name.y - heading.y)).toBeLessThan(1)
    expect(Math.abs(name.height - heading.height)).toBeLessThan(1)
    await page.evaluate(() => history.replaceState(null, ''))
  }
})

test('start page: a topic opens that topic, a tap on the dot of a page opens the search', async ({ page }) => {
  await page.goto('/neu?mock=1&felder=5')
  await page.locator('.fluss').getByRole('button', { name: 'Fernzugriff' }).click()
  await expect(page.locator('.kopf h1')).toHaveText('Fernzugriff')
  await page.locator('.punkt').click()
  await expect(page.locator('.leiste textarea')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(page.locator('.kopf h1')).toHaveText('Fernzugriff')
})
