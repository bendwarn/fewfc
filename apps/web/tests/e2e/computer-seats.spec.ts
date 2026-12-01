import { expect, test, type APIResponse, type BrowserContext } from '@playwright/test'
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
    await expect(page.locator('.player-seat').getByText('電腦 1', { exact: true })).toBeVisible()
    await expect.poll(async () => (await state(context, gameId)).state.pouches.length).toBe(1)
    const preparing = await state(context, gameId)
    expect(preparing.metadata.members).toHaveLength(1)
    expect(preparing.state.pouches).toEqual([{ owner: preparing.metadata.computerPlayers![0], card: null }])
    const human = preparing.metadata.members[0]!.player
    expect(preparing.operationClock?.players).toEqual([human])

    await reloadAppRoute(page)
    expect((await state(context, gameId)).operationClock?.deadlineMs).toBe(preparing.operationClock?.deadlineMs)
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
    for (const label of ['電腦 1', '電腦 2', '電腦 3']) {
      await expect(page.locator('.player-seat').getByText(label, { exact: true })).toBeVisible()
    }

    await expect.poll(async () => (await state(context, gameId)).state.pouches.length).toBe(3)
    const room = await state(context, gameId)
    expect(room.metadata.computerPlayers).toHaveLength(3)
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
    await expect.poll(async () => {
      const { state: game } = await state(context, gameId)
      return game.status === 'InProgress' && game.currentPlayer === human && game.phase === 'ActiveEffects'
    }).toBe(true)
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
    for (const currentPage of [page, guestPage]) {
      await expect(currentPage.locator('.player-seat').getByText('電腦 1', { exact: true })).toBeVisible()
      await expect(currentPage.locator('.player-seat').getByText('電腦 2', { exact: true })).toBeVisible()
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
