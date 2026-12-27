import { expect, test } from '@playwright/test'
import { preview } from './preview'

test('登入頁標題與說明位於五行圖示上方', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 })
  await page.goto(preview('AuthLoginLayout', 'long-methods'))
  const elements = page.locator('.auth-elements')
  await expect(elements).toBeVisible()
  const icons = await elements.boundingBox()
  for (const text of [page.locator('.hero-copy h1'), page.locator('.hero-description')]) {
    await expect(text).toBeVisible()
    const box = await text.boundingBox()
    expect(box!.y + box!.height).toBeLessThanOrEqual(icons!.y)
  }
})

for (const theme of ['light', 'dark']) {
  for (const width of [1440, 1024, 390]) {
    test(`homepage content and entries fit ${theme} at ${width}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 1000 })
      await page.emulateMedia({ reducedMotion: 'reduce' })
      await page.goto(preview('LandingScreen', theme))
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible()
      await expect(page.getByRole('link', { name: '立即遊玩', exact: true })).toHaveAttribute('href', '/rooms')
      await expect(page.getByRole('link', { name: '五行戰鬥牌官方網站', exact: true }).first()).toBeVisible()
      await expect(page.getByRole('button', { name: /^外觀：/ })).toBeVisible()
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
      if (width > 920) {
        const copy = await page.locator('.landing-hero-copy').boundingBox()
        const visual = await page.locator('.hero-visual').boundingBox()
        expect(copy!.x + copy!.width).toBeLessThanOrEqual(visual!.x)
      }
      for (const card of await page.locator('.hero-card').all()) {
        const box = await card.boundingBox()
        expect(box!.x).toBeGreaterThanOrEqual(0)
        expect(box!.x + box!.width).toBeLessThanOrEqual(width)
      }
      await page.getByRole('link', { name: '了解玩法', exact: true }).click()
      await expect(page.getByRole('heading', { name: '三步開局，每手都是選擇' })).toBeInViewport()
      const cards = page.getByRole('list', { name: '五行卡牌展示' })
      await cards.scrollIntoViewIfNeeded()
      await expect(cards.getByRole('listitem')).toHaveCount(5)
      expect(await cards.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true)
    })
  }
}

test('the last notification is reachable in a full list on a small phone', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 480 })
  await page.goto(preview('PlayerShell', 'many-notifications'))
  await page.getByRole('button', { name: '檢視通知，100 則' }).click()
  const panel = page.getByRole('region', { name: '房間通知' })
  const last = panel.getByRole('button', { name: /第 1 桌/ })
  await last.scrollIntoViewIfNeeded()
  await expect(last).toBeInViewport({ ratio: 1 })
  await expect(panel.getByRole('heading')).toBeInViewport({ ratio: 1 })
  await expect(panel.getByRole('button', { name: '清除這則通知' }).last()).toBeInViewport({ ratio: 1 })
  await expect(panel.getByRole('button', { name: '全部清除' })).toBeInViewport({ ratio: 1 })
  await expect(panel.getByRole('button', { name: '開啟瀏覽器通知' })).toBeInViewport({ ratio: 1 })
  expect(await panel.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true)
})

for (const width of [1366, 390, 320]) {
  test(`shared player menu and notifications remain reachable at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 })
    await page.goto(preview('PlayerShell', 'dark'))
    const trigger = page.getByRole('button', { name: '小明的玩家選單' })
    await trigger.click()
    await expect(page.getByRole('button', { name: '帳號設定', exact: true })).toBeInViewport()
    await expect(page.getByRole('button', { name: '登出', exact: true })).toBeInViewport()
    await trigger.press('Escape')
    await expect(trigger).toBeFocused()
    await expect(trigger).toHaveAttribute('aria-expanded', 'false')
    await expect(page.getByRole('button', { name: /好友切磋：輪到你的回合/ })).toBeInViewport()
    await expect(page.getByRole('status')).toHaveText('你已離開原來的房間。')
    const bell = page.getByRole('button', { name: '檢視通知，2 則' })
    await bell.click()
    const panel = page.getByRole('region', { name: '房間通知' })
    await expect(panel).toBeInViewport({ ratio: 1 })
    await expect(panel.getByRole('button', { name: /五行擂臺/ })).toBeInViewport()
    await expect(panel.getByRole('status')).toHaveText('你已離開原來的房間。')
    await expect(page.getByRole('button', { name: /好友切磋：輪到你的回合/ })).toHaveCount(1)
    await trigger.click()
    await expect(panel).toBeHidden()
    await expect(trigger).toHaveAttribute('aria-expanded', 'true')
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
  })
}
