import { expect, test } from '@playwright/test'
import { playerNotificationStorageKey } from '../../app/lib/player-notifications'
import { setupFastTwoPlayerGame, setupFastWaitingRoom, signInAnonymously } from './fixtures'

test('keeps a notification viewable after expiry of the prompt and reload until successful entry', async ({ browser }) => {
  const roomName = `通知保存 ${Date.now()}`
  const room = await setupFastWaitingRoom(browser, { roomName, enabledRuleModules: [] })
  const visitor = await browser.newContext()
  const { page, gameId } = room

  try {
    await page.getByRole('button', { name: '回到大廳' }).click()
    await expect(page.getByRole('heading', { name: '大廳', exact: true })).toBeVisible()
    await expect(page.locator('.connection')).toHaveText('已連線')
    await page.clock.install()

    await signInAnonymously(visitor, 'notification visitor')
    const joined = await visitor.request.post(`/api/games/${gameId}/join`, { data: {} })
    expect(joined.ok()).toBe(true)

    const prompt = page.getByRole('complementary', { name: '玩家通知' })
    const bell = page.getByRole('button', { name: '檢視通知，1 則' })
    const panel = page.getByRole('region', { name: '房間通知' })
    const entry = panel.getByRole('button', { name: /進入房間/ })
    const roomButton = page.locator('.my-rooms-card').getByRole('button').filter({ hasText: roomName })
    const dot = roomButton.getByRole('status', { name: '有房間通知' })
    await expect(prompt).toContainText(roomName)
    await expect(dot).toBeVisible()
    await page.clock.runFor(5000)
    await expect(prompt).toBeHidden()
    await bell.click()
    await expect(entry).toContainText(roomName)
    await bell.press('Escape')
    await expect(panel).toBeHidden()
    await expect(dot).toBeVisible()

    await page.reload({ waitUntil: 'domcontentloaded' })
    await expect(dot).toBeVisible()
    await expect(prompt).toBeHidden()

    // 以 WS 拒絕入房，失敗不能提早消耗通知。
    let denyEntry = true
    await page.routeWebSocket('**/api/notifications/socket', socket => {
      const server = socket.connectToServer()
      socket.onMessage(wire => {
        const request = JSON.parse(String(wire))
        if (denyEntry && request.operation === 'enter' && request.input.gameId === gameId) {
          socket.send(JSON.stringify({ type: 'result', requestId: request.requestId, ok: false,
            error: { statusCode: 403, code: 'forbidden', message: '無法進入房間。' } }))
        } else server.send(wire)
      })
    })
    await page.reload({ waitUntil: 'domcontentloaded' })
    await bell.click()
    await expect(entry).toContainText(roomName)
    await entry.click()
    await page.getByRole('button', { name: '返回大廳' }).click()
    await expect(dot).toBeVisible()
    denyEntry = false

    await bell.click()
    await expect(entry).toContainText(roomName)
    await entry.click()
    await expect(page.locator('.waiting-overlay')).toBeVisible()
    await page.getByRole('button', { name: '回到大廳' }).click()
    await expect(roomButton).toBeVisible()
    await expect(dot).toHaveCount(0)
    await expect(page.getByRole('button', { name: '檢視通知，0 則' })).toBeVisible()

    const left = await visitor.request.post(`/api/games/${gameId}/leave`, { data: {} })
    expect(left.ok()).toBe(true)
    await expect(prompt).toContainText(roomName)
    await prompt.getByRole('button', { name: '關閉通知' }).click()
    await expect(prompt).toBeHidden()
    await expect(dot).toBeVisible()
    await bell.click()
    await expect(entry).toContainText(roomName)
    await bell.press('Escape')
    await roomButton.click()
    await expect(page.locator('.waiting-overlay')).toBeVisible()
    await expect(page.getByRole('button', { name: '檢視通知，0 則' })).toBeVisible()
  } finally {
    await visitor.close()
    await room.close()
  }
})

for (const kind of ['removed', 'dissolved'] as const) {
  test(`${kind} redirects the current room while keeping its five-second reason without a room action or persistence`, async ({ browser }) => {
    const roomName = `暫時通知 ${kind} ${Date.now()}`
    const game = await setupFastTwoPlayerGame(browser, {
      roomName,
      enabledRuleModules: [],
      activeMatch: false,
    })
    const { guest: page, guestContext, hostContext, gameId } = game

    try {
      await expect(page.locator('.connection')).toHaveText('已連線')
      await page.clock.install()
      const sessionResponse = await guestContext.request.get('/api/auth/get-session')
      expect(sessionResponse.ok()).toBe(true)
      const session = await sessionResponse.json() as { user: { id: string } }
      const endpoint = kind === 'removed' ? 'remove' : 'dissolve'
      const result = await hostContext.request.post(`/api/games/${gameId}/${endpoint}`, {
        data: kind === 'removed' ? { userId: session.user.id } : {},
      })
      expect(result.ok()).toBe(true)

      await expect(page).toHaveURL(/\/rooms$/)
      const prompt = page.getByRole('complementary', { name: '玩家通知' })
      await expect(prompt).toContainText(kind === 'removed' ? `你已被移出「${roomName}」。` : `「${roomName}」已解散。`)
      await expect(prompt.getByRole('button', { name: /進入房間/ })).toHaveCount(0)
      const stored = await page.evaluate((key) => {
        const value = JSON.parse(window.localStorage.getItem(key) ?? '{}')
        return value.notifications ?? []
      }, playerNotificationStorageKey(session.user.id))
      expect(stored).toEqual([])

      await page.clock.runFor(5000)
      await expect(prompt).toBeHidden()
      await page.getByRole('button', { name: '檢視通知，0 則' }).click()
      await expect(page.getByRole('region', { name: '房間通知' })).toHaveText(/目前沒有通知/)
      await page.reload({ waitUntil: 'domcontentloaded' })
      await expect(page.getByRole('heading', { name: '大廳', exact: true })).toBeVisible()
      await expect(prompt).toBeHidden()
    } finally {
      await game.close()
    }
  })
}
