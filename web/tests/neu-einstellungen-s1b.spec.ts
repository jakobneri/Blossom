import { expect, test } from '@playwright/test'

test('agents: change a right, hide a field', async ({ page }) => {
  await page.goto('/neu/einstellungen/agenten?mock=1&felder=5')
  const agent = page.locator('section.agent').first()
  const del = agent.getByRole('switch', { name: 'löschen' })
  await expect(del).toHaveAttribute('aria-checked', 'true')
  await del.click()
  await expect(del).toHaveAttribute('aria-checked', 'false')
  await agent.getByRole('switch', { name: 'Gaming' }).click()
  await expect(agent.getByRole('switch', { name: 'Gaming' })).toHaveAttribute('aria-checked', 'false')
})

test('history: an agent change is marked and can be undone', async ({ page }) => {
  await page.goto('/neu/einstellungen/datei?mock=1')
  await expect(page.locator('mark.fresh')).toHaveText('Assistent A')
  await page.getByRole('button', { name: 'Zurücknehmen' }).first().click()
  await expect(page.getByText('zurückgenommen').first()).toBeVisible()
})

test('fonts: upload a file, wrong type is refused', async ({ page }) => {
  await page.goto('/neu/einstellungen/aussehen?mock=1')
  const input = page.locator('input[type=file]')
  await input.setInputFiles({ name: 'x.txt', mimeType: 'text/plain', buffer: Buffer.from('nope') })
  await page.getByRole('button', { name: 'Hochladen' }).click()
  await expect(page.getByRole('alert')).toContainText('Dateityp nicht unterstützt')
  await input.setInputFiles({ name: 'Meine Schrift.woff2', mimeType: 'font/woff2', buffer: Buffer.from('x') })
  await page.getByRole('button', { name: 'Hochladen' }).click()
  await expect(page.getByRole('radio', { name: 'Meine Schrift' }).first()).toBeVisible()
})
