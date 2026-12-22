import { expect, test } from '@playwright/test'

test('interface switch: choosing the old interface saves and leads there', async ({ page }) => {
  await page.goto('/neu/einstellungen/aussehen?mock=1')
  const group = page.getByRole('radiogroup', { name: 'Oberfläche' })
  await expect(group.getByRole('radio', { name: 'Neue Oberfläche' })).toHaveAttribute('aria-checked', 'true')
  await group.getByRole('radio', { name: 'Alte Oberfläche' }).click()
  await page.waitForURL(/\/f\/$/)
})
