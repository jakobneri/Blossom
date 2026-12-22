import { expect, test } from '@playwright/test'

test('field opens by name, closes with Escape; dot and unassigned hint are there', async ({ page }) => {
  await page.clock.setFixedTime(new Date(2026, 0, 5, 12))
  await page.goto('/neu?mock=1&felder=5')
  const name = page.getByRole('button', { name: 'Reisen' })
  await expect(name).toBeVisible()
  await expect(page.getByRole('button', { name: '3 nicht zugeordnet' })).toBeVisible()
  await name.focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('heading', { level: 1, name: 'Reisen' })).toBeVisible()
  await expect(page.getByRole('button', { name: '3 nicht zugeordnet' })).toBeHidden()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(0)
})

test('reduced motion: field is open at once', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.goto('/neu?mock=1&felder=8')
  await page.getByRole('button', { name: 'Musik' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Musik' })).toBeVisible()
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
