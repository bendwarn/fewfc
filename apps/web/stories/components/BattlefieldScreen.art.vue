<script setup lang="ts">
import BattlefieldStoryScreen from './BattlefieldStoryScreen.vue'
import { createExampleGameState, createFourPlayerGameState, exampleCards } from '../fixtures/components'
import type { PublicCard } from '../../app/types/fewfc'
import { createConclusionState } from '../fixtures/conclusion'
import DarkTheme from './DarkTheme.vue'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'

defineArt(BattlefieldStoryScreen)

type Props = InstanceType<typeof BattlefieldStoryScreen>['$props']

const displayNames = { alice: '小明', bob: '小華', carol: '小美', dave: '小安' }

const visualHand: PublicCard[] = [
  { id: 11, label: '土 2', element: 'Earth', level: 2, secretStrategies: [] },
  { id: 12, label: '水 3', element: 'Water', level: 3, secretStrategies: [] },
  { id: 13, label: '木 2', element: 'Wood', level: 2, secretStrategies: [] },
  { id: 14, label: '木 4', element: 'Wood', level: 4, secretStrategies: [] },
  { id: 15, label: '金 1', element: 'Metal', level: 1, secretStrategies: [] },
]

function woodVisualState({ fourPlayers = false, handCount = 5, opponentCount = 4 }: {
  fourPlayers?: boolean
  handCount?: 5 | 10
  opponentCount?: 4 | 5
} = {}) {
  const state = fourPlayers ? fourPlayerLiveState() : createExampleGameState()
  state.status = 'InProgress'
  state.environment = 'Wood'
  state.currentPlayer = 'alice'
  state.turnNumber = 4
  state.phase = 'Action'
  state.hp = state.hp.slice(0, 2).map((entry, index) => ({ ...entry, hp: index === 0 ? 167 : 200 }))
  state.initialHp = state.hp.map(entry => ({ ...entry, hp: 200 }))
  state.deckCount = 32
  state.hands = state.players.map(player => ({
    player: player.id,
    cards: player.id === 'alice'
      ? { kind: 'known', cards: Array.from({ length: handCount }, (_, index) => ({ ...visualHand[index % visualHand.length]!, id: 11 + index })) }
      : { kind: 'hidden', count: opponentCount },
  }))
  state.previousTurnFormation = {
    player: 'bob',
    formationId: 'wood-bloom',
    formationName: '青木陣',
    cards: { kind: 'known', cards: [1, 2, 4].map((level, index) => ({
      id: 31 + index, label: `木 ${level}`, element: 'Wood', level, secretStrategies: [],
    })) },
  }
  return state
}

function fourPlayerLiveState() {
  const state = createFourPlayerGameState()
  state.environment = 'Wood'
  state.currentPlayer = 'alice'
  state.turnNumber = 4
  state.phase = 'Action'
  state.hp = [{ team: 'sun', hp: 150 }, { team: 'moon', hp: 132 }]
  state.initialHp = [{ team: 'sun', hp: 180 }, { team: 'moon', hp: 180 }]
  return state
}

function fourPlayerSharedDiscardState() {
  const state = fourPlayerLiveState()
  state.turnNumber = 4
  state.deckCount = 32
  state.discard = exampleCards
  state.lastCompletedTurnDiscards = [{ player: 'carol', card: exampleCards[2]!, turnNumber: 3 }]
  return state
}

function fourPlayerPersonalDiscardState() {
  const state = fourPlayerLiveState()
  const discardCards = [
    ...exampleCards,
    { id: 4, label: '金 1', element: 'Metal' as const, level: 1, secretStrategies: [] },
    { id: 5, label: '土 2', element: 'Earth' as const, level: 2, secretStrategies: [] },
    { id: 6, label: '火 1', element: 'Fire' as const, level: 1, secretStrategies: [] },
    { id: 7, label: '水 1', element: 'Water' as const, level: 1, secretStrategies: [] },
    { id: 8, label: '木 2', element: 'Wood' as const, level: 2, secretStrategies: [] },
    { id: 9, label: '金 2', element: 'Metal' as const, level: 2, secretStrategies: [] },
    { id: 10, label: '土 1', element: 'Earth' as const, level: 1, secretStrategies: [] },
  ]
  const counts = [1, 2, 3, 4]
  let cursor = 0
  state.turnNumber = 4
  state.enabledRuleModules = ['personal-deck']
  state.playerDecks = state.turnOrder.map((player, index) => ({
    player,
    cards: { kind: 'hidden' as const, count: 24 - index * 3 },
  }))
  state.playerDiscards = state.turnOrder.map((player, index) => {
    const cards = discardCards.slice(cursor, cursor + counts[index]!)
    cursor += counts[index]!
    return { player, cards }
  })
  state.lastCompletedTurnDiscards = state.playerDiscards.map(pile => ({
    player: pile.player,
    card: pile.cards.at(-1)!,
    turnNumber: 3,
  }))
  return state
}

function choiceRequiredState(decisionPlayer: 'alice' | 'dave' = 'alice') {
  const state = fourPlayerLiveState()
  state.currentPlayer = 'bob'
  state.pendingChoice = {
    visibility: 'visible',
    choiceId: 42,
    player: decisionPlayer,
    reason: { type: 'revelation' },
    choice: { type: 'card', cards: exampleCards, minimum: 1, maximum: 1, canDecline: false },
  }
  return state
}

function currentPlayerExpandedState() {
  const state = fourPlayerLiveState()
  state.currentPlayer = 'bob'
  return state
}

const twoPlayerState = createExampleGameState()
twoPlayerState.phase = 'Action'
twoPlayerState.environment = null

const fireSpiritState = fourPlayerLiveState()
fireSpiritState.environment = 'Fire'

const motionAcceptanceState = structuredClone(fireSpiritState)
motionAcceptanceState.previousTurnFormation = {
  player: 'carol',
  formationId: 'wood-bloom',
  formationName: '青木陣',
  cards: { kind: 'known', cards: exampleCards },
}

const base = {
  state: fourPlayerLiveState(),
  displayNames,
  anchorPlayer: 'alice',
  mode: 'live',
} satisfies Props
const currentPlayerExpandedProps = { ...base, state: currentPlayerExpandedState() } satisfies Props
const offTurnDecisionProps = {
  ...base,
  state: choiceRequiredState('dave'),
} satisfies Props
const fourPlayerSharedDiscardProps = { ...base, state: fourPlayerSharedDiscardState() } satisfies Props
const fourPlayerPersonalDiscardPilesProps = { ...base, state: fourPlayerPersonalDiscardState() } satisfies Props
const fourPlayerObserverProps = { ...base, state: fourPlayerLiveState(), anchorPlayer: null } satisfies Props
const fourPlayerReplayProps = { ...base, state: fourPlayerLiveState(), anchorPlayer: 'carol', mode: 'replay' } satisfies Props
const twoPlayerNoEnvironmentProps = { ...base, state: twoPlayerState, anchorPlayer: 'alice' } satisfies Props
const darkFourPlayerProps = { ...base, state: fourPlayerLiveState() } satisfies Props
const woodTwoPlayerVisualProps = { ...base, state: woodVisualState() } satisfies Props
const woodFourPlayerVisualProps = { ...base, state: woodVisualState({ fourPlayers: true }) } satisfies Props
const longHandVisualProps = {
  ...base,
  state: woodVisualState({ fourPlayers: true, handCount: 10 }),
  displayNames: { ...displayNames, alice: '名字很長的五行旅人', bob: '另一位名字很長的旅人' },
} satisfies Props
const desktopRevealHeaderProps = { ...base, state: woodVisualState(), showSiteHeader: true } satisfies Props
const twoPlayerAlwaysExpandedProps = { ...base, state: woodVisualState(), showMotionDemo: true } satisfies Props

function personalDuel() {
  const state = woodVisualState({ opponentCount: 5 })
  state.enabledRuleModules = ['personal-deck']
  state.playerDecks = state.turnOrder.map(player => ({ player, cards: { kind: 'hidden' as const, count: 24 } }))
  return state
}

const retrievedDiscard = personalDuel()
retrievedDiscard.currentPlayer = 'bob'
retrievedDiscard.phase = 'ActiveEffects'

retrievedDiscard.enabledRuleModules.push('discard-retrieval')

retrievedDiscard.playerDecks.find(deck => deck.player === 'bob')!.cards = {
  kind: 'partiallyKnown',
  cards: [exampleCards[0]!, ...Array<null>(24).fill(null)],
}
const twoPlayerFullOpponentHandProps = { ...base, state: retrievedDiscard } satisfies Props

const clearWind = personalDuel()

clearWind.enabledRuleModules.push('star', 'five-directions-legend', 'hero-schools', 'confluence-generation')
clearWind.currentPlayer = 'bob'
clearWind.professions = [{ player: 'bob', id: 'confluence:clear-wind-envoy', name: '晴風使', abilities: ['順風'] }]
clearWind.pendingChoice = { visibility: 'hidden', player: 'bob', reason: { type: 'clearWindTenThousandMiles' } }

clearWind.hands.find(hand => hand.player === 'bob')!.cards = { kind: 'hidden', count: 1 }

clearWind.playerDecks.find(deck => deck.player === 'bob')!.cards = { kind: 'hidden', count: 24 - 10 }
const twoPlayerClearWindChoiceProps = { ...base, state: clearWind } satisfies Props

const expandedOpponent = woodVisualState({ fourPlayers: true, opponentCount: 5 })
expandedOpponent.currentPlayer = 'bob'
expandedOpponent.professions = [{ player: 'bob', id: 'ink-seeker', name: '尋墨客', abilities: ['觀星', '借勢'] }]
expandedOpponent.shields = [{ player: 'bob', value: 20 }]
expandedOpponent.teamStars = [{ team: 'moon', star: 'Metal' }]
expandedOpponent.starHistories = [{ player: 'bob', stars: ['Fire', 'Earth', 'Metal'] }]
expandedOpponent.spirits = [{ player: 'bob', spirit: 'Fire', power: 2 }]
expandedOpponent.pouches = [{ owner: 'bob', card: null }]
const expandedOpponentHandProps = { ...base, state: expandedOpponent, showMotionDemo: true } satisfies Props
const lightMetalVisualProps = { ...base, state: { ...woodVisualState(), environment: 'Metal' } } satisfies Props
const fireSpiritSplendorProps = { ...base, state: fireSpiritState, showSplendorMenu: true } satisfies Props
const motionAcceptanceProps = { ...base, state: motionAcceptanceState, showMotionDemo: true } satisfies Props
const responseNeededWhileReadingProps = { ...base, state: fourPlayerSharedDiscardState(), showMotionDemo: true } satisfies Props
const themeAcceptanceProps = { ...base, state: fourPlayerLiveState() } satisfies Props
const terminalVictoryProps = { ...base, state: createConclusionState(), showSiteHeader: true } satisfies Props
const terminalDrawProps = { ...base, state: createConclusionState('draw', true) } satisfies Props
const terminalDirectVictoryProps = { ...base, state: createConclusionState('direct'), competition: true } satisfies Props
const terminalAutomaticProps = { ...base, state: createConclusionState('automatic') } satisfies Props
const terminalDiscardRetrievalProps = { ...base, state: createConclusionState('retrieval') } satisfies Props
const terminalWithoutResolutionProps = { ...base, state: createConclusionState('no-resolution') } satisfies Props
const terminalObserverProps = { ...base, state: createConclusionState('hidden', true), anchorPlayer: null } satisfies Props
const terminalReplayProps = { ...base, state: createConclusionState('victory', true), mode: 'replay', anchorPlayer: 'bob' } satisfies Props

const checkCurrentPlayerExpanded = definePlay(async ({ canvasElement, expect }) => {
  const bob = canvasElement.querySelector<HTMLElement>('.seat-top[aria-label*="小華"]')
  const carol = canvasElement.querySelector<HTMLElement>('.seat-top[aria-label*="小美"]')
  if (!bob || !carol) throw new Error('缺少固定順序的上方玩家欄位')
  expect(bob).toHaveAttribute('aria-current', 'true')
  expect(bob).toHaveClass('is-expanded')
  await new Promise(resolve => window.setTimeout(resolve, 260))
  expect(bob.getBoundingClientRect().width > carol.getBoundingClientRect().width).toBe(true)
})

const checkOffTurnDecision = definePlay(async ({ canvasElement, expect }) => {
  const bob = canvasElement.querySelector<HTMLElement>('.seat-top[aria-label*="小華"]')
  const dave = canvasElement.querySelector<HTMLElement>('.seat-top[aria-label*="小安"]')
  if (!bob || !dave) throw new Error('缺少目前回合玩家或決策玩家')
  expect(bob.getAttribute('aria-label')).toContain('回合玩家')
  expect(dave.getAttribute('aria-label')).toContain('目前決策者')
  expect(bob).toHaveClass('is-expanded')
  expect(dave).toHaveClass('needs-response')
  expect(dave).not.toHaveClass('is-expanded')
  await new Promise(resolve => window.setTimeout(resolve, 260))
  expect(bob.getBoundingClientRect().width > dave.getBoundingClientRect().width).toBe(true)
  const order = [...canvasElement.querySelectorAll<HTMLElement>('.seat-top')]
    .map(seat => seat.getAttribute('aria-label')?.split('，')[0])
  expect(order).toEqual(['小華', '小美', '小安'])
})

const checkFourPlayerSharedDiscard = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const page = within(canvasElement.ownerDocument.body)
  await userEvent.click(canvas.getByRole('button', { name: /查看共用棄牌詳情/ }))
  const detail = await page.findByRole('dialog', { name: '目前棄牌 3 · 牌庫 32' })
  await waitFor(() => expect(detail).toBeVisible())
  const woodRow = within(detail).getByRole('row', { name: /^木 / })
  expect(within(woodRow).getAllByRole('cell')[0]).toHaveTextContent(/1/)
})

const checkFourPlayerPersonalDiscardPiles = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const page = within(canvasElement.ownerDocument.body)
  const piles = [
    { player: '小明', count: 1, deck: 24, element: '火', level: 3 },
    { player: '小華', count: 2, deck: 21, element: '木', level: 1 },
    { player: '小美', count: 3, deck: 18, element: '火', level: 1 },
    { player: '小安', count: 4, deck: 15, element: '土', level: 1 },
  ]
  expect(canvasElement.querySelectorAll('.player-seat').length).toBe(4)
  expect(canvasElement.querySelectorAll('.seat-discard-control').length).toBe(4)
  expect(canvasElement.querySelectorAll('.discard-position-top').length).toBe(3)
  expect(canvasElement.querySelectorAll('.discard-position-bottom').length).toBe(1)
  expect(canvasElement.querySelectorAll('.discard-position-left, .discard-position-right').length).toBe(0)
  expect(canvasElement.querySelectorAll('.shared-discard-dock').length).toBe(0)
  for (const pile of piles) {
    await userEvent.click(canvas.getByRole('button', { name: new RegExp(`查看${pile.player}的棄牌詳情`) }))
    const detail = await page.findByRole('dialog', {
      name: `${pile.player}目前棄牌 ${pile.count} · 牌庫 ${pile.deck}`,
    })
    const row = within(detail).getByRole('row', { name: new RegExp(`^${pile.element} `) })
    expect(within(row).getAllByRole('cell')[pile.level - 1]).toHaveTextContent(/1/)
    await userEvent.click(within(detail).getByRole('button', { name: '關閉詳情' }))
  }
  const details = canvas.getAllByRole('button', { name: /查看.*的詳細資訊/ })
  expect(details.length).toBe(4)
  for (const trigger of details) {
    await userEvent.click(trigger)
    const detail = await page.findByRole('dialog')
    expect(detail.querySelector('.player-detail-facts')).toHaveTextContent(/隊伍/)
    await waitFor(() => expect(document.activeElement).toBe(within(detail).getByRole('button', { name: '關閉詳情' })))
    await userEvent.keyboard('{Escape}')
    await waitFor(() => expect(page.queryByRole('dialog')).not.toBeInTheDocument())
    expect(document.activeElement).toBe(trigger)
  }
})

const checkMotionAcceptance = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const readBattlefieldGeometry = () => [
    '.battle-stage-strip',
    '.team-hp-strip',
    '.seat-top',
    '.center-stack',
    '.board-center',
    '.formation-field',
    '.formation-cards',
    '.formation-card',
    '.seat-bottom',
    '.seat-bottom .seat-hand',
  ].flatMap((selector) => [...canvasElement.querySelectorAll<HTMLElement>(selector)]
    .map((element, index) => {
      const { x, y, width, height } = element.getBoundingClientRect()
      if (selector === '.seat-top') return { selector, index, y: Math.round(y * 10) / 10, height: Math.round(height * 10) / 10 }
      return {
        selector,
        index,
        x: Math.round(x * 10) / 10,
        y: Math.round(y * 10) / 10,
        width: Math.round(width * 10) / 10,
        height: Math.round(height * 10) / 10,
      }
    }))

  const assertGeometryStable = (
    before: ReturnType<typeof readBattlefieldGeometry>,
    after: ReturnType<typeof readBattlefieldGeometry>,
    phase: string,
  ) => {
    if (before.length !== after.length) {
      throw new Error(`${phase} 改變戰場元素數量：${before.length} → ${after.length}`)
    }
    const differences = after.flatMap((entry, index) => {
      const expected = before[index]
      const matches = expected && Object.entries(entry).every(([key, actual]) => {
        const prior = (expected as Record<string, unknown>)[key]
        return typeof actual === 'number' && typeof prior === 'number'
          ? Math.abs(actual - prior) < 0.5
          : actual === prior
      })
      return matches ? [] : [{ expected, actual: entry }]
    })
    if (differences.length) throw new Error(`${phase} 改變戰場幾何：${JSON.stringify(differences)}`)
  }

  const handCard = canvasElement.querySelector<HTMLButtonElement>(
    '.seat-bottom .seat-hand .game-card[data-card-id="1"]',
  )
  if (!handCard) throw new Error('缺少可選取的火 3 手牌')
  const handCardBefore = handCard.getBoundingClientRect()
  await userEvent.click(handCard)
  expect(handCard).toHaveAttribute('aria-pressed', 'true')
  await waitFor(() => {
    const selectedCard = handCard.getBoundingClientRect()
    expect(selectedCard.top < handCardBefore.top - 10).toBe(true)
    expect(selectedCard.height > handCardBefore.height * 1.03).toBe(true)
  })
  const selectionBadge = handCard.querySelector<HTMLElement>('.game-card-selected')
  if (!selectionBadge) throw new Error('缺少手牌選取狀態節點')
  expect(window.getComputedStyle(selectionBadge).display).toBe('none')
  await userEvent.click(handCard)

  const before = readBattlefieldGeometry()
  const currentRecordGroup = canvasElement.querySelector('.battle-record-group[aria-current="step"]')
  if (!currentRecordGroup) throw new Error('戰局紀錄缺少目前回合高亮')
  expect(currentRecordGroup.textContent).toContain('目前回合')
  await userEvent.click(canvas.getByRole('button', { name: '切換回合提示' }))
  await new Promise(resolve => window.setTimeout(resolve, 240))
  const afterTurnSwitch = readBattlefieldGeometry()
  assertGeometryStable(before, afterTurnSwitch, '切換回合提示')
  await userEvent.click(canvas.getByRole('button', { name: '切換回合提示' }))
  await new Promise(resolve => window.setTimeout(resolve, 240))
  assertGeometryStable(before, readBattlefieldGeometry(), '還原回合提示')

  const beforePlay = readBattlefieldGeometry()
  await userEvent.click(canvas.getByRole('button', { name: '預覽成功出牌' }))
  expect(canvas.getByRole('button', { name: '重設出牌預覽' })).toBeVisible()
  expect(canvasElement.querySelectorAll('.card-flight-ghost').length).toBe(1)
  const afterPlay = readBattlefieldGeometry()
  assertGeometryStable(beforePlay, afterPlay, '出牌動畫')
  await new Promise(resolve => window.setTimeout(resolve, 550))
  await userEvent.click(canvas.getByRole('button', { name: '重設出牌預覽' }))
})

const checkResponseNeededWhileReading = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const page = within(canvasElement.ownerDocument.body)
  await userEvent.click(canvas.getByRole('button', { name: /查看共用棄牌詳情/ }))
  const detail = await page.findByRole('dialog', { name: '目前棄牌 3 · 牌庫 32' })
  // 模擬對局更新抵達，避免滑鼠點擊外部預覽控制先關閉詳情。
  canvas.getByRole('button', { name: '模擬必要選擇' }).click()
  await waitFor(() => {
    expect(detail).toBeVisible()
    expect(within(detail).getByRole('alert')).toHaveTextContent(/需要你回應/)
    expect(within(detail).getByRole('button', { name: /前往選擇/ })).toBeVisible()
  })
})

const checkThemeAcceptance = definePlay(async ({ canvasElement, expect }) => {
  const root = canvasElement.ownerDocument.documentElement
  const previousTheme = root.dataset.theme
  const readTheme = () => {
    const board = canvasElement.querySelector<HTMLElement>('.battlefield')
    const seat = canvasElement.querySelector<HTMLElement>('.player-seat')
    if (!board || !seat) throw new Error('缺少戰場主題驗收元件')
    return {
      canvas: window.getComputedStyle(board).getPropertyValue('--app-canvas').trim(),
      text: window.getComputedStyle(board).color,
      background: window.getComputedStyle(board.closest('.battle-scene') ?? board).backgroundColor,
      glass: window.getComputedStyle(seat).backgroundImage,
    }
  }
  try {
    root.dataset.theme = 'light'
    const light = readTheme()
    root.dataset.theme = 'dark'
    const dark = readTheme()
    expect(dark.canvas).not.toBe(light.canvas)
    expect(dark.text).not.toBe(light.text)
    expect(dark.background).not.toBe(light.background)
    expect(dark.glass).not.toBe(light.glass)
  } finally {
    if (previousTheme) root.dataset.theme = previousTheme
    else delete root.dataset.theme
  }
})

const checkTerminalVictory = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const result = within(canvas.getByRole('region', { name: '對局結算' }))
  await waitFor(() => expect(result.getByRole('heading', { name: '我方 勝利' })).toBeVisible())
  await waitFor(() => expect(canvas.getByText('戰局結束', { selector: '.turn-capsule strong' })).toBeVisible())
  expect(canvas.getByRole('meter', { name: '對方隊伍 HP' })).toHaveAttribute('aria-valuenow', '0')
  expect(canvasElement.querySelectorAll('.is-your-turn, .needs-response, .player-seat.acting').length).toBe(0)
  expect(canvasElement.querySelector('.action-dock-slot')).toBe(null)
  expect(result.getByRole('button', { name: '返回房間' })).toBeVisible()
})
</script>

<art title="完整戰場畫面" category="對局" tags="battlefield,ui-migration">
  <variant name="four-player-live" default>
    <BattlefieldStoryScreen v-bind="base" />
  </variant>
  <variant name="current-player-expanded" :play="checkCurrentPlayerExpanded">
    <BattlefieldStoryScreen v-bind="currentPlayerExpandedProps" />
  </variant>
  <variant name="off-turn-decision" :play="checkOffTurnDecision">
    <BattlefieldStoryScreen v-bind="offTurnDecisionProps" />
  </variant>
  <variant name="four-player-shared-discard" :play="checkFourPlayerSharedDiscard">
    <BattlefieldStoryScreen v-bind="fourPlayerSharedDiscardProps" />
  </variant>
  <variant name="four-player-personal-discard-piles" :play="checkFourPlayerPersonalDiscardPiles">
    <BattlefieldStoryScreen v-bind="fourPlayerPersonalDiscardPilesProps" />
  </variant>
  <variant name="four-player-observer">
    <BattlefieldStoryScreen v-bind="fourPlayerObserverProps" />
  </variant>
  <variant name="four-player-replay">
    <BattlefieldStoryScreen v-bind="fourPlayerReplayProps" />
  </variant>
  <variant name="two-player-no-environment">
    <BattlefieldStoryScreen v-bind="twoPlayerNoEnvironmentProps" />
  </variant>
  <variant name="dark-four-player">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="darkFourPlayerProps" />
    </DarkTheme>
  </variant>
  <variant name="wood-two-player-visual">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="woodTwoPlayerVisualProps" />
    </DarkTheme>
  </variant>
  <variant name="wood-four-player-visual">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="woodFourPlayerVisualProps" />
    </DarkTheme>
  </variant>
  <variant name="long-hand-visual">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="longHandVisualProps" />
    </DarkTheme>
  </variant>
  <variant name="desktop-reveal-header">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="desktopRevealHeaderProps" />
    </DarkTheme>
  </variant>
  <variant name="two-player-always-expanded">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="twoPlayerAlwaysExpandedProps" />
    </DarkTheme>
  </variant>
  <variant name="two-player-full-opponent-hand">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="twoPlayerFullOpponentHandProps" />
    </DarkTheme>
  </variant>
  <variant name="two-player-clear-wind-choice">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="twoPlayerClearWindChoiceProps" />
    </DarkTheme>
  </variant>
  <variant name="expanded-opponent-hand">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="expandedOpponentHandProps" />
    </DarkTheme>
  </variant>
  <variant name="light-metal-visual">
    <BattlefieldStoryScreen v-bind="lightMetalVisualProps" />
  </variant>
  <variant name="fire-spirit-splendor">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="fireSpiritSplendorProps" />
    </DarkTheme>
  </variant>
  <variant name="motion-acceptance" :play="checkMotionAcceptance">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="motionAcceptanceProps" />
    </DarkTheme>
  </variant>
  <variant name="response-needed-while-reading" :play="checkResponseNeededWhileReading">
    <BattlefieldStoryScreen v-bind="responseNeededWhileReadingProps" />
  </variant>
  <variant name="theme-acceptance" :play="checkThemeAcceptance">
    <BattlefieldStoryScreen v-bind="themeAcceptanceProps" />
  </variant>
  <variant name="terminal-victory" :play="checkTerminalVictory">
    <BattlefieldStoryScreen v-bind="terminalVictoryProps" />
  </variant>
  <variant name="terminal-victory-dark">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="terminalVictoryProps" />
    </DarkTheme>
  </variant>
  <variant name="terminal-draw">
    <BattlefieldStoryScreen v-bind="terminalDrawProps" />
  </variant>
  <variant name="terminal-direct-victory">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="terminalDirectVictoryProps" />
    </DarkTheme>
  </variant>
  <variant name="terminal-automatic">
    <BattlefieldStoryScreen v-bind="terminalAutomaticProps" />
  </variant>
  <variant name="terminal-discard-retrieval">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="terminalDiscardRetrievalProps" />
    </DarkTheme>
  </variant>
  <variant name="terminal-without-resolution">
    <BattlefieldStoryScreen v-bind="terminalWithoutResolutionProps" />
  </variant>
  <variant name="terminal-observer">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="terminalObserverProps" />
    </DarkTheme>
  </variant>
  <variant name="terminal-replay">
    <DarkTheme>
      <BattlefieldStoryScreen v-bind="terminalReplayProps" />
    </DarkTheme>
  </variant>
</art>
