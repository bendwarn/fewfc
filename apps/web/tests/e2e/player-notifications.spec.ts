import { expect, test, type WebSocketRoute } from '@playwright/test'
import { playerNotificationHandledIdStorageKey, playerNotificationStorageKey } from '../../app/lib/player-notifications'
import { setupFastTwoPlayerGame, setupFastWaitingRoom, signInAnonymously } from './fixtures'

test('two tabs suppress the foreground battle, send one browser notice in the background and sync clearing', async ({ browser }) => {
  const game = await setupFastTwoPlayerGame(browser, { enabledRuleModules: [] })
  const { host, hostContext, gameId } = game
  const sockets: WebSocketRoute[] = []
  try {
    // 無頭瀏覽器中的分頁可同時有焦點。明確指定前景狀態，記錄通知而不打擾測試機使用者。
    await hostContext.addInitScript(() => {
      let visible = location.pathname.startsWith('/rooms/')
      Object.defineProperty(document, 'hasFocus', { value: () => visible })
      Object.defineProperty(document, 'visibilityState', { get: () => visible ? 'visible' : 'hidden' })
      window.addEventListener('background-test-tab', () => {
        visible = false
        document.dispatchEvent(new Event('visibilitychange'))
      })
      Object.defineProperty(window, 'Notification', { value: class {
        static permission = 'granted'
        constructor(_title: string, options: NotificationOptions) {
          const sent = JSON.parse(sessionStorage.getItem('sent') ?? '[]')
          sessionStorage.setItem('sent', JSON.stringify([...sent, options.body]))
        }
        close() {}
      } })
    })
    await hostContext.routeWebSocket('**/api/notifications/socket', socket => {
      socket.connectToServer()
      sockets.push(socket)
    })
    await host.reload({ waitUntil: 'domcontentloaded' })
    await expect(host.locator('.game-page[data-in-game="true"]')).toBeAttached()
    await expect(host.locator('.connection')).toHaveText('已連線')
    const lobby = await hostContext.newPage()
    await lobby.goto('/rooms', { waitUntil: 'domcontentloaded' })
    await expect(lobby.locator('.connection')).toHaveText('已連線')
    expect(sockets).toHaveLength(2)
    const session = await (await hostContext.request.get('/api/auth/get-session')).json()
    const key = playerNotificationHandledIdStorageKey(session.user.id)
    async function send(id: string, room: string) {
      const data = { id, gameId: room, kind: 'yourTurn', message: `輪到你行動（${id}）`, createdAt: new Date().toISOString() }
      for (const socket of [...sockets].reverse()) socket.send(JSON.stringify({ type: 'notification', data }))
      await expect.poll(() => host.evaluate(k => JSON.parse(localStorage.getItem(k) ?? '{}').ids, key)).toContain(id)
    }
    const sent = async () => (await Promise.all([host, lobby].map(page =>
      page.evaluate(() => JSON.parse(sessionStorage.getItem('sent') ?? '[]') as string[])))).flat()

    await send('foreground', gameId)
    await expect(lobby.getByRole('button', { name: '檢視通知，0 則' })).toBeVisible()
    expect(await sent()).toEqual([])
    await send('elsewhere', 'another-room')
    await expect(host.getByRole('complementary', { name: '玩家通知' })).toContainText('elsewhere')
    await host.evaluate(() => window.dispatchEvent(new Event('background-test-tab')))
    await send('background', gameId)
    await expect.poll(sent).toHaveLength(2)
    expect(await sent()).toEqual(expect.arrayContaining(['輪到你行動（elsewhere）', '輪到你行動（background）']))
    await lobby.getByRole('button', { name: '檢視通知，2 則' }).click()
    const list = lobby.getByRole('region', { name: '房間通知' })
    await list.getByRole('listitem').filter({ hasText: 'elsewhere' }).getByRole('button', { name: '清除這則通知' }).click()
    await expect(list.getByRole('listitem')).toHaveCount(1)
    await expect(host.locator('.notification-trigger')).toHaveAccessibleName('檢視通知，1 則')
    await list.getByRole('button', { name: '全部清除' }).click()
    await expect(list).toContainText('目前沒有通知')
    await expect(host.locator('.notification-trigger')).toHaveAccessibleName('檢視通知，0 則')
    await lobby.reload({ waitUntil: 'domcontentloaded' })
    await expect(lobby.getByRole('button', { name: '檢視通知，0 則' })).toBeVisible()
  } finally {
    await game.close()
  }
})

test('waiting room notices use the worker after explicit permission on browsers without direct notifications', async ({ browser }) => {
  const room = await setupFastWaitingRoom(browser, { enabledRuleModules: [] })
  const visitor = await browser.newContext()
  const { page, gameId } = room
  try {
    // 保留實際的註冊與啟用流程，只替換系統權限對話框和最終顯示。
    await page.addInitScript(() => {
      Object.defineProperty(window, 'Notification', { value: class {
        static permission = 'default'
        static async requestPermission() { return this.permission = 'granted' }
        constructor() { throw new TypeError('Use showNotification') }
      } })
      ServiceWorkerRegistration.prototype.showNotification = async function (title, options) {
        sessionStorage.setItem('worker-notice', JSON.stringify({ title, gameId: options?.data.gameId }))
      }
    })
    await page.reload({ waitUntil: 'domcontentloaded' })
    await expect(page.locator('.waiting-overlay')).toBeVisible()
    const bell = page.getByRole('button', { name: /檢視通知/ })
    await bell.click()
    await page.getByRole('button', { name: '開啟瀏覽器通知' }).click()
    await expect(page.getByText('已開啟瀏覽器通知')).toBeVisible()
    await bell.press('Escape')
    await signInAnonymously(visitor, 'notification visitor')
    const joined = await visitor.request.post(`/api/games/${gameId}/join`, { data: {} })
    expect(joined.ok()).toBe(true)
    await expect(page.getByRole('complementary', { name: '玩家通知' })).toContainText('已加入')
    await expect.poll(() => page.evaluate(() => JSON.parse(sessionStorage.getItem('worker-notice') ?? '{}')))
      .toEqual({ title: '五行戰鬥牌', gameId })
  } finally {
    await visitor.close()
    await room.close()
  }
})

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
