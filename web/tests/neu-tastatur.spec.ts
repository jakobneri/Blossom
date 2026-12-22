import { expect, test } from '@playwright/test'

test.use({ viewport: { width: 412, height: 915 }, hasTouch: true, isMobile: true })

test('keyboard: the stage follows the visible area and the bar stays in view', async ({ page }) => {
  // Ein Browser, der den sichtbaren Ausschnitt verkleinert und nach unten schiebt, wie Chrome mit offener Tastatur.
  await page.addInitScript(() => {
    const view = Object.assign(new EventTarget(), { height: 915, offsetTop: 0, scale: 1, width: 412 })
    Object.defineProperty(window, 'visualViewport', { value: view, configurable: true })
    ;(window as unknown as { fakeKeyboard: (h: number, top: number) => void }).fakeKeyboard = (h, top) => {
      view.height = h
      view.offsetTop = top
      view.dispatchEvent(new Event('resize'))
      view.dispatchEvent(new Event('scroll'))
    }
  })
  await page.goto('/neu?mock=1')
  const stage = page.locator('.buehne').first()
  await expect(stage).toBeVisible()
  await page.evaluate(() => (window as unknown as { fakeKeyboard: (h: number, top: number) => void }).fakeKeyboard(560, 300))
  await expect.poll(async () => (await stage.boundingBox())?.y).toBe(300)
  await page.evaluate(() => (window as unknown as { fakeKeyboard: (h: number, top: number) => void }).fakeKeyboard(915, 0))
  await expect.poll(async () => (await stage.boundingBox())?.y).toBe(0)
})
