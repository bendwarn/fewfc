import { roomStateFrames, waitForGameCommand } from './realtime-helpers'
import { expect, test, type BrowserContext, type Page } from '@playwright/test'
import type { GameRoomMetadata } from '../../shared/game-room'
import { gotoAppRoute, signInAnonymously } from './fixtures'

async function json(context: BrowserContext, path: string, data?: unknown) {
  const response = await context.request.fetch(path, {
    method: data === undefined ? 'GET' : 'POST',
    data,
  })
  return { response, body: await response.json() as Record<string, unknown> }
}

async function roomPage(context: BrowserContext, gameId: string): Promise<Page> {
  const page = await context.newPage()
  await gotoAppRoute(page, `/rooms/${gameId}`)
  return page
}

function initialPouchCommit(page: Page) {
  return waitForGameCommand(page, action => action.type === 'chooseInitialPouch')
}

test('full and active rooms admit observers, skip offline FIFO entries, and promote a connected observer', async ({ browser }) => {
  // 流程同時建立五個瀏覽器工作階段並完成開局、補位與觀戰檢查。
  test.setTimeout(120_000)
  const contexts = await Promise.all(Array.from({ length: 5 }, () => browser.newContext()))
  const [host, guest, offlineObserver, connectedObserver, activeObserver] = contexts
  try {
    await Promise.all(contexts.map((context, index) => signInAnonymously(context, `observer flow ${index}`)))
    const created = await json(host!, '/api/games', {
      name: `觀戰流程 ${Date.now()}`, access: 'public', capacity: 2,
    })
    expect(created.response.ok()).toBe(true)
    const gameId = String(created.body.gameId)
    expect((await json(guest!, `/api/games/${gameId}/join`, {})).response.ok()).toBe(true)
    const offlineJoined = await json(offlineObserver!, `/api/games/${gameId}/join`, {})
    expect(offlineJoined.response.ok()).toBe(true)
    const offlineObserverId = String((offlineJoined.body.metadata as { observers: Array<{ userId: string }> }).observers[0]?.userId)
    const connectedJoined = await json(connectedObserver!, `/api/games/${gameId}/join`, {})
    expect(connectedJoined.response.ok()).toBe(true)
    const connectedObserverId = String((connectedJoined.body.metadata as { observers: Array<{ userId: string }> }).observers[1]?.userId)

    const [hostPage, guestPage, observerPage] = await Promise.all([
      roomPage(host!, gameId), roomPage(guest!, gameId), roomPage(connectedObserver!, gameId),
    ])
    await expect(observerPage.getByRole('button', { name: '離開觀戰' })).toBeVisible()
    await expect(observerPage.getByText('觀戰者（依候補順序）')).toBeVisible()
    await expect.poll(() => roomStateFrames(observerPage).some(({ metadata }) =>
      metadata.observers.some(observer => observer.userId === connectedObserverId && observer.connected),
    )).toBe(true)

    // 先讓客人的房間連線就緒，再用離房操作結束該分頁的房間流程。
    await expect(guestPage.getByRole('button', { name: '準備 →' })).toBeEnabled()
    await guestPage.getByRole('button', { name: '離開', exact: true }).click()
    await expect(guestPage).toHaveURL(/\/rooms$/)
    await expect(observerPage.getByRole('button', { name: '準備 →' })).toBeVisible()
    await expect(observerPage.getByText('已補為玩家，請準備')).toBeVisible()
    const promoted = await json(connectedObserver!, `/api/games/${gameId}`)
    const metadata = promoted.body.metadata as GameRoomMetadata
    expect(metadata.members).toHaveLength(2)
    expect(metadata.members.find(member => member.userId === connectedObserverId)?.ready).toBe(false)
    expect(metadata.observers.map(observer => observer.userId)).toEqual([offlineObserverId])

    // 補位者以自己的牌組重新準備，並可正常開始此局。
    expect((await json(connectedObserver!, `/api/games/${gameId}/ready`, {})).response.ok()).toBe(true)
    expect((await json(host!, `/api/games/${gameId}/start`, {})).response.ok()).toBe(true)
    // 兩位玩家皆完成自己的初始錦囊，才會進入發牌後的私有手牌投影。
    const observerPouch = initialPouchCommit(observerPage)
    await observerPage.getByRole('dialog', { name: '選擇初始錦囊' })
      .getByRole('button', { name: /作為初始錦囊/ }).first().click()
    expect((await observerPouch).ok).toBe(true)
    const hostPouch = initialPouchCommit(hostPage)
    await hostPage.getByRole('dialog', { name: '選擇初始錦囊' })
      .getByRole('button', { name: /作為初始錦囊/ }).first().click()
    expect((await hostPouch).ok).toBe(true)
    await expect(observerPage.getByRole('region', { name: '五行戰鬥牌對戰桌' })).toBeVisible()
    const promotedState = await json(connectedObserver!, `/api/games/${gameId}`)
    const promotedPlayer = (promotedState.body.metadata as { members: Array<{ userId: string, player: string }> })
      .members.find(member => member.userId === connectedObserverId)?.player
    const ownHand = (promotedState.body.state as { hands: Array<{ player: string, cards: { kind: string } }> })
      .hands.find(hand => hand.player === promotedPlayer)
    expect(ownHand?.cards.kind).toBe('known')

    // 已開局仍可加入，但只能取得 Observer 投影與離開觀戰操作。
    const activeJoined = await json(activeObserver!, `/api/games/${gameId}/join`, {})
    expect(activeJoined.response.ok()).toBe(true)
    const activeObserverId = String((activeJoined.body.metadata as { observers: Array<{ userId: string }> }).observers.at(-1)?.userId)
    const observerState = activeJoined.body.state as {
      hands: Array<{ cards: { kind: string } }>
      playerDecks: Array<{ cards: { kind: string } }>
    }
    expect(observerState.hands.every(hand => hand.cards.kind === 'hidden')).toBe(true)
    expect(observerState.playerDecks.every(deck => deck.cards.kind === 'hidden')).toBe(true)
    const activeObserverPage = await roomPage(activeObserver!, gameId)
    await expect(activeObserverPage.getByRole('button', { name: '離開觀戰' })).toBeVisible()
    expect((await json(activeObserver!, `/api/games/${gameId}/ready`, {})).response.status()).toBe(403)
    expect((await json(activeObserver!, `/api/games/${gameId}/reset`, {})).response.status()).toBe(403)
    const activeVersion = activeJoined.body.activeGameVersion as { gameInstanceId: string }
    expect((await json(activeObserver!, `/api/games/${gameId}/commands`, {
      commandId: crypto.randomUUID(), gameInstanceId: activeVersion.gameInstanceId,
      transactionId: crypto.randomUUID(), action: { type: 'passAction', reason: 'NoCardsInHand' },
    })).response.status()).toBe(403)
    expect((await json(host!, `/api/games/${gameId}/remove`, { userId: activeObserverId })).response.status()).toBe(409)

    await activeObserverPage.getByRole('button', { name: '離開觀戰' }).click()
    await expect(activeObserverPage).toHaveURL(/\/rooms$/)
    await hostPage.close()
    await guestPage.close()
    await observerPage.close()
    await activeObserverPage.close()
  } finally {
    await Promise.all(contexts.map(context => context.close()))
  }
})
