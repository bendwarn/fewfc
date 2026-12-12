import { devices, expect, test, type Locator, type Page } from '@playwright/test'
import { allowsVerticalScroll, iphone16Pro } from './mobile-viewports'

const story = (id: string) => `/iframe.html?id=${encodeURIComponent(id)}&viewMode=story`

// 在點擊前檢查，避免 Playwright 自動捲動掩蓋畫面溢出。
async function expectReachable(control: Locator) {
  if (allowsVerticalScroll(control.page().viewportSize()!)) await expect(control).toBeVisible()
  else await expect(control).toBeInViewport({ ratio: 1 })
}

async function fits(container: Locator) {
  await expectReachable(container)
  const overflow = await container.evaluate(element => ({
    x: element.scrollWidth - element.clientWidth,
    y: element.scrollHeight - element.clientHeight,
    top: element.scrollTop,
    page: window.scrollY,
  }))
  expect(overflow.x).toBe(0)
  if (!allowsVerticalScroll(container.page().viewportSize()!)) {
    expect(overflow).toMatchObject({ y: 0, top: 0, page: 0 })
  }
}

async function openWaitingRoom(page: Page, role: string) {
  await page.goto(story(`頁面-正式房間--${role}-waiting`))
  await expect(page.locator('.waiting-members > span')).toHaveCount(4)
  await fits(page.locator('.waiting-overlay'))
}

test.use({ hasTouch: true })

for (const viewport of [iphone16Pro.viewport, { width: 1366, height: 768 }]) {
  test(`房間背景尚未載入時不顯示戰場（${viewport.width}px）`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await page.route('**/backgrounds/private-room.webp', route => route.abort())
    await page.goto(story('頁面-正式房間--full-waiting'))
    await expect(page.getByRole('button', { name: '開始遊戲 →' })).toBeVisible()
    await expect(page.getByRole('region', { name: '五行戰鬥牌對戰桌' })).toHaveCount(0)
    await expect(page.getByRole('heading', { name: '戰局紀錄', includeHidden: true })).toHaveCount(0)
    await expect(page.locator('.battle-layout')).toHaveCSS('background-image', 'none')
  })
}

for (const model of ['iPhone 11 Pro', 'iPhone 13 Pro', 'iPhone 15 Pro', 'iPhone 16 Pro', 'iPhone 17 Pro']) {
  const { viewport, screen } = devices[model]!
  test.describe(`${model} ${allowsVerticalScroll(viewport) ? '可垂直捲動' : '無須捲動'}`, () => {
    test.use({ viewport })

    async function fitsBothHeights(container: Locator) {
      await fits(container)
      await container.page().setViewportSize(screen!)
      await fits(container)
      await container.page().setViewportSize(viewport)
    }

    test('大廳分頁與限時建房', async ({ page }) => {
      await page.goto(story('大廳-完整大廳畫面--long-room-list'))
      await fitsBothHeights(page.locator('.app-shell'))
      const list = page.getByRole('region', { name: '我的房間' })
      await list.getByRole('button', { name: '下一頁' }).tap()
      await expect(list.getByText('FA6K2M', { exact: false })).toBeVisible()
      await fits(page.locator('.app-shell'))
      await page.getByRole('button', { name: '建立房間', exact: true }).tap()
      const dialog = page.getByRole('dialog', { name: '建立房間' })
      await fits(dialog)
      await expect(dialog.getByLabel('房間名稱')).not.toBeFocused()
      await dialog.getByRole('button', { name: /團隊對戰/ }).tap()
      await dialog.getByRole('button', { name: '私人房間' }).tap()
      await dialog.getByRole('button', { name: '限時模式' }).tap()
      await dialog.getByLabel('操作時限').selectOption('120')
      await dialog.locator('summary').tap()
      await dialog.getByRole('radio', { name: '5.16' }).check()
      await fitsBothHeights(dialog)
      await dialog.getByRole('button', { name: '建立房間 →' }).tap()
      await expect(dialog).toBeHidden()
    })

    test('滿席私人房、規則與候補移除', async ({ page }) => {
      await openWaitingRoom(page, 'full')
      await fitsBothHeights(page.locator('.waiting-overlay'))
      for (const name of ['返回大廳', '複製邀請連結', '儲存本局', '開始遊戲 →', '解散']) {
        await expectReachable(page.getByRole('button', { name }))
      }
      await page.getByRole('button', { name: /調整規則/ }).tap()
      const rules = page.getByRole('dialog', { name: '調整規則' })
      await rules.locator('summary').tap()
      await expect(rules.getByRole('checkbox', { name: '錦囊' })).toBeEnabled()
      await fitsBothHeights(rules)
      await rules.getByRole('button', { name: '完成' }).tap()
      await page.getByRole('button', { name: /觀戰者/ }).tap()
      const queue = page.getByRole('dialog', { name: '觀戰者' })
      await fitsBothHeights(queue)
      await queue.getByRole('button', { name: '下一頁' }).tap()
      await expect(queue.getByRole('button', { name: '移除 候補玩家 7' })).toBeVisible()
      await fits(queue)
      await queue.getByRole('button', { name: '完成' }).tap()
      await fits(page.locator('.waiting-overlay'))
    })
  })
}

test('iPhone 16 Pro 玩家與觀戰者無須捲動即可查看規則、準備或離開', async ({ page }) => {
  await page.setViewportSize(iphone16Pro.viewport)
  for (const role of ['guest', 'observer']) {
    await openWaitingRoom(page, role)
    const action = role === 'guest' ? '取消準備 →' : '離開觀戰'
    await expect(page.getByRole('button', { name: action })).toBeInViewport({ ratio: 1 })
    await page.getByRole('button', { name: /查看規則/ }).tap()
    const rules = page.getByRole('dialog', { name: '查看規則' })
    await expect(rules.getByRole('checkbox', { name: '星辰圖記' })).toBeDisabled()
    await fits(rules)
    await rules.getByRole('button', { name: '完成' }).tap()
    await fits(page.locator('.waiting-overlay'))
  }
})
