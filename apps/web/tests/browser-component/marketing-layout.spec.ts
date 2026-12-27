import { expect, test } from '@playwright/test'

test('landing layout keeps its hero readable without horizontal overflow', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/')

  const desktopLayout = await page.evaluate(() => {
    const copy = document.querySelector('.landing-hero-copy')?.getBoundingClientRect()
    const visual = document.querySelector('.hero-visual')?.getBoundingClientRect()
    return {
      fitsViewport: document.documentElement.scrollWidth <= window.innerWidth,
      columnsAreSeparated: Boolean(copy && visual && copy.right <= visual.left),
    }
  })
  expect(desktopLayout).toEqual({ fitsViewport: true, columnsAreSeparated: true })

  await page.setViewportSize({ width: 375, height: 812 })
  await expect(page.getByRole('link', { name: '五行戰鬥牌官方網站' }).first()).toBeVisible()
  await expect(page.getByRole('button', { name: /^外觀：/ })).toBeVisible()
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
})

test('登入頁能切換建立帳號與登入表單', async ({ page }) => {
  // 登入頁掛載後才查詢登入方式，避免在伺服器產生的按鈕尚未綁定事件前點擊。
  const mounted = page.waitForRequest('**/api/auth-capabilities')
  await page.goto('/login')
  await mounted
  const name = page.getByLabel('玩家名稱')
  await expect(page.getByRole('heading', { name: '登入對戰' })).toBeVisible()
  await page.getByRole('button', { name: '還沒有帳號？建立帳號' }).click()
  await expect(name).toBeVisible()
  await page.getByRole('button', { name: '已經有帳號？返回登入' }).click()
  await expect(name).toBeHidden()
  await expect(page.getByRole('heading', { name: '登入對戰' })).toBeVisible()
})
