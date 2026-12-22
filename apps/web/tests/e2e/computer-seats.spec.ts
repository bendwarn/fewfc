import { expect, test, type APIResponse, type BrowserContext } from '@playwright/test'
import { COMPUTER_PLAYER_NAME_POOL } from '../../shared/computer-player-names'
import type { GameRoomResponse, OnlineGameAction, PlayableActionsResponse } from '../../shared/game-room'
import { gotoAppRoute, reloadAppRoute, setupFastWaitingRoom, signInAnonymously } from './fixtures'
import { waitForGameCommand } from './realtime-helpers'

const pouchRules = ['personal-deck', 'five-directions-legend', 'star', 'hero-schools', 'spirit', 'pouch']

async function read<T>(request: Promise<APIResponse>): Promise<T> {
  const response = await request
  expect(response.ok(), `${response.status()}: ${await response.text()}`).toBe(true)
  return response.json() as Promise<T>
}

const state = (context: BrowserContext, gameId: string) => read<GameRoomResponse>(
  context.request.get(`/api/games/${gameId}`),
)

function computerSeatLabels({ computerPlayers = [], computerPlayerNames = {} }: GameRoomResponse['metadata']) {
  expect(Object.keys(computerPlayerNames).sort()).toEqual([...computerPlayers].sort())
  const names = computerPlayers.map(player => computerPlayerNames[player])
  expect(names.every(name => COMPUTER_PLAYER_NAME_POOL.some(candidate => candidate === name))).toBe(true)
  expect(new Set(names).size).toBe(computerPlayers.length)
  return names.map(name => `${name}（電腦）`)
}

function command<T = GameRoomResponse>(
  context: BrowserContext, room: GameRoomResponse, action: OnlineGameAction,
) {
  const commandId = crypto.randomUUID()
  return read<T>(context.request.post(`/api/games/${room.gameId}/commands`, { data: {
    commandId,
    gameInstanceId: room.activeGameVersion!.gameInstanceId,
    transactionId: room.activeTransactionId ?? `transaction:${commandId}`,
    action,
  } }))
}

test('限時 1v1 的電腦席會完成準備與回合，重載仍保留同一席', async ({ browser }) => {
  const { context, page, gameId, close } = await setupFastWaitingRoom(browser, {
    enabledRuleModules: pouchRules,
    operationTimeLimitSeconds: 30,
  })
  try {
    const start = page.getByRole('button', { name: '開始遊戲 →' })
    await expect(start).toBeDisabled()
    await page.getByRole('checkbox', { name: /由電腦補位/ }).check()
    await start.click()
    await expect.poll(async () => (await state(context, gameId)).state.pouches.length).toBe(1)
    const preparing = await state(context, gameId)
    const labels = computerSeatLabels(preparing.metadata)
    expect(labels).toHaveLength(1)
    const computerSeat = page.locator('.player-seat').getByText(labels[0]!, { exact: true })
    await expect(computerSeat).toBeVisible()
    expect(preparing.metadata.members).toHaveLength(1)
    expect(preparing.state.pouches).toEqual([{ owner: preparing.metadata.computerPlayers![0], card: null }])
    const human = preparing.metadata.members[0]!.player
    expect(preparing.operationClock?.players).toEqual([human])

    await reloadAppRoute(page)
    const reloaded = await state(context, gameId)
    expect(reloaded.operationClock?.deadlineMs).toBe(preparing.operationClock?.deadlineMs)
    expect(reloaded.metadata.computerPlayerNames).toEqual(preparing.metadata.computerPlayerNames)
    await expect(computerSeat).toBeVisible()
    const selection = page.getByRole('dialog', { name: '選擇初始錦囊' })
    await expect(selection).toBeVisible()
    const accepted = waitForGameCommand(page, action => action.type === 'chooseInitialPouch')
    await selection.getByRole('button', { name: /作為初始錦囊/ }).first().click()
    expect((await accepted).ok).toBe(true)
    await expect.poll(async () => {
      const { state: game } = await state(context, gameId)
      return game.currentPlayer === human && game.phase === 'ActiveEffects' && !game.pendingChoice
    }).toBe(true)

    const turn = await state(context, gameId)
    const hand = turn.state.hands.find(player => player.player === human)?.cards
    expect(hand?.kind).toBe('known')
    if (hand?.kind !== 'known') throw new Error('房主手牌未公開給自己')
    const cards = [hand.cards[0]!.id]
    const offers = await command<PlayableActionsResponse>(context, turn, { type: 'playableActions', player: human, cards })
    const formation = offers.playableActions.find(offer => offer.type === 'performFormation')
    if (!formation || formation.type !== 'performFormation') throw new Error('無法從單張牌完成陣法')
    const afterAction = await command(context, turn, {
      type: 'performFormation', player: human,
      formationId: formation.id,
      cards: formation.cards,
      starSubstitutionCard: formation.starSubstitution?.card,
      matchOptionRole: formation.matchOption?.role,
      matchOptionCard: formation.matchOption?.card,
      matchOptionSlots: formation.matchOption?.slots,
    })
    expect(afterAction.receipt?.outcome).toBe('accepted')
    const choice = afterAction.state.pendingChoice
    if (!choice || choice.visibility !== 'visible' || choice.choice.type !== 'card') throw new Error('缺少回合抽牌棄牌')
    const afterDiscard = await command(context, afterAction, {
      type: 'answerChoice', player: human, choiceId: choice.choiceId,
      answer: { type: 'cards', cards: [choice.choice.cards[0]!.id] },
    })
    expect(afterDiscard.receipt?.outcome).toBe('accepted')
    await expect.poll(async () => {
      const { state: game, operationClock } = await state(context, gameId)
      return { turn: game.turnNumber, currentPlayer: game.currentPlayer, clockPlayers: operationClock?.players }
    }).toEqual({ turn: turn.state.turnNumber + 2, currentPlayer: human, clockPlayers: [human] })
  } finally {
    await close()
  }
})

test('房主可以用三個電腦單人開 2v2', async ({ browser }) => {
  const { context, page, gameId, close } = await setupFastWaitingRoom(browser, { capacity: 4, enabledRuleModules: pouchRules })
  try {
    await page.getByRole('checkbox', { name: /由電腦補位/ }).check()
    await page.getByRole('button', { name: '開始遊戲 →' }).click()
    await expect.poll(async () => (await state(context, gameId)).state.pouches.length).toBe(3)
    const room = await state(context, gameId)
    expect(room.metadata.computerPlayers).toHaveLength(3)
    for (const label of computerSeatLabels(room.metadata)) {
      await expect(page.locator('.player-seat').getByText(label, { exact: true })).toBeVisible()
    }
    const human = room.metadata.members[0]!.player
    expect(room.state.initialPouchSelection?.remainingPlayers).toEqual([human])
    const humanTeam = room.state.players.find(player => player.id === human)?.team
    expect(humanTeam).toBeDefined()
    const teammate = room.state.players.find(player => player.id !== human && player.team === humanTeam)
    expect(room.metadata.computerPlayers).toContain(teammate?.id)

    const accepted = waitForGameCommand(page, action => action.type === 'chooseInitialPouch')
    await page.getByRole('dialog', { name: '選擇初始錦囊' })
      .getByRole('button', { name: /作為初始錦囊/ }).first().click()
    expect((await accepted).ok).toBe(true)
    await expect.poll(async () => (await state(context, gameId)).state.status).toBe('InProgress')
    // 若房主排在後面，先逐一等候前面的電腦回合完成。
    const humanTurn = room.state.turnOrder.indexOf(human) + 1
    for (let turn = 2; turn <= humanTurn; turn += 1) {
      await expect.poll(async () => (await state(context, gameId)).state.turnNumber).toBeGreaterThanOrEqual(turn)
    }
    await expect.poll(async () => {
      const { state: game } = await state(context, gameId)
      return game.status === 'InProgress' && game.currentPlayer === human && game.phase === 'ActiveEffects'
    }).toBe(true)
  } finally {
    await close()
  }
})

test('手機進入四人房後可查看電腦席、查詢手牌行動並重載同一局', async ({ browser }) => {
  const { context, page, gameId, close } = await setupFastWaitingRoom(browser, {
    capacity: 4, enabledRuleModules: ['personal-deck'],
  })
  try {
    await page.setViewportSize({ width: 393, height: 694 })
    const more = page.getByRole('button', { name: '更多功能' })
    await expect(more).toBeHidden()
    await page.getByRole('checkbox', { name: /由電腦補位/ }).check()
    await page.getByRole('button', { name: '開始遊戲 →' }).click()
    await expect(more).toBeVisible()
    await more.click()
    await expect(page.getByRole('button', { name: /檢視通知/ })).toBeVisible()
    await more.click()

    const room = await state(context, gameId)
    const [label] = computerSeatLabels(room.metadata)
    await page.getByRole('button', { name: `查看${label}的詳細資訊` }).click()
    const detail = page.getByRole('dialog', { name: `${label}的對局資訊` })
    await detail.getByRole('button', { name: '關閉詳情' }).click()

    const hand = page.getByRole('group', { name: `${room.metadata.members[0]!.displayName}的手牌` })
    const card = hand.getByRole('button').first()
    await expect(card).toBeEnabled({ timeout: 15_000 })
    const query = waitForGameCommand(page, action => action.type === 'playableActions' && action.cards.length === 1)
    await card.click()
    expect((await query).ok).toBe(true)
    await expect(card).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByRole('region', { name: '行動' })).toContainText('已選 1 張')
    await reloadAppRoute(page)
    await expect(more).toHaveAttribute('aria-expanded', 'false')
    await expect(card).toHaveAttribute('aria-pressed', 'false')
    expect((await state(context, gameId)).metadata.gameInstanceId).toBe(room.metadata.gameInstanceId)
  } finally {
    await close()
  }
})

test('2v2 以兩個電腦補實際缺額，真人準備與隊伍仍依房間流程', async ({ browser }) => {
  const { context, page, gameId, close } = await setupFastWaitingRoom(browser, { capacity: 4, enabledRuleModules: pouchRules })
  const guest = await browser.newContext()
  try {
    await signInAnonymously(guest, '2v2 guest')
    await read(guest.request.post(`/api/games/${gameId}/join`, { data: {} }))
    const guestPage = await guest.newPage()
    await gotoAppRoute(guestPage, `/rooms/${gameId}`)
    const guestReady = guestPage.getByRole('button', { name: '準備 →' })
    await expect(guestReady).toBeEnabled()
    expect((await guest.request.post(`/api/games/${gameId}/start`, { data: { fillWithComputers: true } })).status()).toBe(403)

    const start = page.getByRole('button', { name: '開始遊戲 →' })
    await page.getByRole('checkbox', { name: /由電腦補位/ }).check()
    await expect(start).toBeDisabled()
    await guestReady.click()
    await expect(start).toBeEnabled()
    await start.click()

    await expect.poll(async () => (await state(context, gameId)).state.pouches.length).toBe(2)
    const room = await state(context, gameId)
    expect(room.metadata.members).toHaveLength(2)
    expect(room.metadata.computerPlayers).toHaveLength(2)
    expect(room.state.initialPouchSelection?.remainingPlayers.sort()).toEqual(room.metadata.members.map(member => member.player).sort())
    expect(room.state.pouches.every(pouch => pouch.card === null && room.metadata.computerPlayers!.includes(pouch.owner))).toBe(true)
    const teamSizes = Object.values(Object.groupBy(room.state.players, player => player.team)).map(team => team!.length)
    expect(teamSizes).toEqual([2, 2])
    const labels = computerSeatLabels(room.metadata)
    expect((await state(guest, gameId)).metadata.computerPlayerNames).toEqual(room.metadata.computerPlayerNames)
    for (const currentPage of [page, guestPage]) {
      for (const label of labels) {
        await expect(currentPage.locator('.player-seat').getByText(label, { exact: true })).toBeVisible()
      }
      const accepted = waitForGameCommand(currentPage, action => action.type === 'chooseInitialPouch')
      await currentPage.getByRole('dialog', { name: '選擇初始錦囊' })
        .getByRole('button', { name: /作為初始錦囊/ }).first().click()
      expect((await accepted).ok).toBe(true)
    }
    await expect.poll(async () => (await state(context, gameId)).state.status).toBe('InProgress')
  } finally {
    await Promise.allSettled([close(), guest.close()])
  }
})

test('手機房主可開私人團隊房、調整規則，玩家用房碼加入並準備後由電腦補位', async ({ browser }) => {
  const phone = { viewport: { width: 390, height: 664 }, hasTouch: true }
  const owner = await browser.newContext(phone)
  const visitor = await browser.newContext(phone)
  try {
    await Promise.all([signInAnonymously(owner, '房主'), signInAnonymously(visitor, '訪客')])
    const host = await owner.newPage()
    const guest = await visitor.newPage()
    await Promise.all([gotoAppRoute(host, '/rooms'), gotoAppRoute(guest, '/rooms')])

    await host.getByRole('button', { name: '建立房間', exact: true }).tap()
    const create = host.getByRole('dialog', { name: '建立房間' })
    await create.getByLabel('房間名稱').fill('好友隊戰')
    await create.getByRole('button', { name: /團隊對戰/ }).tap()
    await create.getByRole('button', { name: '私人房間' }).tap()
    await create.getByRole('button', { name: '限時模式' }).tap()
    await create.getByRole('button', { name: '建立房間 →' }).tap()
    await expect(host.getByRole('heading', { name: '好友隊戰' })).toBeVisible()
    const code = (await host.getByText(/^房號 /).innerText()).split(' ')[1]!
    await host.getByRole('button', { name: /調整規則/ }).tap()
    const star = host.getByRole('checkbox', { name: '星辰圖記' })
    await expect(star).toBeChecked()
    await star.tap()
    await expect(star).toBeEnabled()
    await expect(star).not.toBeChecked()
    await host.getByRole('button', { name: '完成', exact: true }).tap()

    await guest.getByLabel('房間代碼').fill(code)
    await guest.getByRole('button', { name: '加入', exact: true }).tap()
    await guest.getByRole('button', { name: /查看規則/ }).tap()
    const guestStar = guest.getByRole('checkbox', { name: '星辰圖記' })
    await expect(guestStar).toBeDisabled()
    await expect(guestStar).not.toBeChecked()
    await guest.getByRole('button', { name: '完成', exact: true }).tap()
    await guest.getByRole('button', { name: '準備 →' }).tap()
    await host.getByRole('checkbox', { name: /由電腦補位/ }).tap()
    await host.getByRole('button', { name: '開始遊戲 →' }).tap()
    await expect(guest.locator('.waiting-overlay')).toBeHidden()
    const room = await state(owner, host.url().split('/').at(-1)!)
    expect(room.metadata.computerPlayers).toHaveLength(2)
    expect(room.metadata.operationTimeLimitSeconds).toBe(60)
    expect(room.metadata.enabledRuleModules).not.toContain('star')
  } finally {
    await Promise.all([owner.close(), visitor.close()])
  }
})
