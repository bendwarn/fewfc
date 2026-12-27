<script setup lang="ts">
import { ref } from 'vue'
import BattlefieldBoard from '../../app/components/BattlefieldBoard.vue'
import { createExampleGameState, createFourPlayerGameState, exampleCards } from '../fixtures/components'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'

defineArt(BattlefieldBoard)

type Props = InstanceType<typeof BattlefieldBoard>['$props']

const displayNames = { alice: '小明', bob: '小華', carol: '小美', dave: '小安' }

const twoPlayerState = createExampleGameState()
twoPlayerState.currentPlayer = 'bob'
twoPlayerState.phase = 'Action'
twoPlayerState.environment = 'Water'

const fourPlayerState = createFourPlayerGameState()

const exposedForeignHandState = createFourPlayerGameState()

exposedForeignHandState.hands.find(hand => hand.player === 'alice')!.exposedCardIds = [exampleCards[1]!.id]

exposedForeignHandState.hands.find(hand => hand.player === 'bob')!.cards = {
  kind: 'partiallyKnown',
  cards: [exampleCards[0]!, null, exampleCards[1]!],
}

const fourPlayerReplayState = createFourPlayerGameState()
fourPlayerReplayState.hands = fourPlayerReplayState.turnOrder.map((player, index) => ({
  player,
  cards: { kind: 'known', cards: index === 0 ? exampleCards.slice(0, 2) : [exampleCards[index % exampleCards.length]!] },
}))

const replayHandState = createExampleGameState()
replayHandState.currentPlayer = 'bob'

replayHandState.hands[1]!.cards = { kind: 'known', cards: [exampleCards[0]!] }

replayHandState.statuses.push({
  id: 'cannot-act',
  owner: { kind: 'player', id: 'bob' },
  kind: 'CannotAct',
  presentation: 'cannotAct',
  duration: { type: 'permanent' },
})

const totemState = createExampleGameState()
totemState.totems = [{ player: 'alice', totem: 'AzureHorn', name: '青角圖騰' }]

const multiModulePlayerDetailState = createExampleGameState()
multiModulePlayerDetailState.ruleVersion = '5.17'
multiModulePlayerDetailState.enabledRuleModules = [
  'star',
  'hero-schools',
  'discard-retrieval',
  'personal-deck',
  'five-directions-legend',
  'spirit',
  'jianghu',
  'confluence-generation',
  'dark-glimmer',
  'echo',
  'tribulation',
  'pouch',
  'totem-formation',
]
multiModulePlayerDetailState.turnNumber = 3
multiModulePlayerDetailState.currentPlayer = 'alice'
multiModulePlayerDetailState.phase = 'Action'
multiModulePlayerDetailState.hands = [
  { player: 'alice', cards: { kind: 'known', cards: exampleCards.slice(0, 2) } },
  { player: 'bob', cards: { kind: 'hidden', count: 5 } },
]
multiModulePlayerDetailState.teamStars = [{ team: 'team:alice', star: 'Metal' }]
multiModulePlayerDetailState.starHistories = [{ player: 'alice', stars: ['Fire', 'Wood'] }]
multiModulePlayerDetailState.spirits = [{ player: 'alice', spirit: 'Fire', power: 2 }]
multiModulePlayerDetailState.totems = [{ player: 'alice', totem: 'AzureHorn', name: '青角圖騰' }]
multiModulePlayerDetailState.professions = [{
  player: 'alice',
  id: 'ink-seeker',
  name: '尋墨客',
  abilities: ['觀星', '借勢'],
}]
multiModulePlayerDetailState.pouches = [
  { owner: 'alice', card: exampleCards[2]! },
  { owner: 'bob', card: null },
]
multiModulePlayerDetailState.coveredPassives = [{
  owner: 'alice',
  formationId: null,
  cards: { kind: 'hidden', count: 2 },
  starSubstitution: null,
}]
multiModulePlayerDetailState.playerDecks = [
  { player: 'alice', cards: { kind: 'partiallyKnown', cards: [{ id: 4, label: '金 1', element: 'Metal', level: 1, secretStrategies: [] }, null] } },
  { player: 'bob', cards: { kind: 'hidden', count: 10 } },
]
multiModulePlayerDetailState.jianghuStates = [{
  owner: 'alice',
  kind: 'ThousandBlades',
  remainingTurns: 1,
  expiresOnTurn: 3,
}]
multiModulePlayerDetailState.statuses = [{
  id: 'dark-glimmer-gale-rain',
  owner: { kind: 'player', id: 'alice' },
  kind: 'GaleRain',
  presentation: 'galeRain',
  duration: { type: 'untilTurnEnd', player: 'alice' },
}]
multiModulePlayerDetailState.limitedUses = [{
  owner: 'alice',
  key: 'confluence-tailwind',
  presentation: 'tailwind',
  remaining: 0,
  maximum: 1,
}]
multiModulePlayerDetailState.confluenceCardObligations = [{
  owner: 'alice',
  card: exampleCards[1]!.id,
  allowProfessionFormation: true,
}]
multiModulePlayerDetailState.scheduledEchoes = [{
  player: 'alice',
  melody: 'warFire',
  dueTurnNumber: 5,
}]
multiModulePlayerDetailState.flowStates = [{ player: 'alice', layers: 2 }]
multiModulePlayerDetailState.formationSuppressions = [{
  source: 'bob',
  target: 'alice',
  formationName: '烈焰陣',
  expiresOnTurnNumber: 4,
}]
multiModulePlayerDetailState.scheduledPlantEarth = [{ player: 'alice', dueTurnNumber: 5 }]

const personalDeckState = createExampleGameState()
personalDeckState.enabledRuleModules = ['personal-deck']
personalDeckState.turnNumber = 3
personalDeckState.playerDecks = [
  { player: 'alice', cards: { kind: 'hidden', count: 12 } },
  { player: 'bob', cards: { kind: 'hidden', count: 10 } },
]
personalDeckState.playerDiscards = [
  { player: 'alice', cards: [exampleCards[0]!] },
  { player: 'bob', cards: [] },
]
personalDeckState.lastCompletedTurnDiscards = [
  { player: 'alice', card: exampleCards[0]!, turnNumber: 1 },
]

const terminalState = createExampleGameState()

const winningTeam = terminalState.players[0]!.team

const losingTeam = terminalState.players[1]!.team
terminalState.status = 'Finished'
terminalState.hp = terminalState.hp.map(entry => ({ ...entry, hp: entry.team === losingTeam ? 0 : entry.hp }))
terminalState.gameConclusion = {
  outcome: { type: 'winner', team: winningTeam },
  causes: [{ type: 'teamHpDepleted', teams: [losingTeam] }],
}
terminalState.terminalResolution = {
  type: 'formation',
  player: 'alice',
  formationId: 'fire-attack',
  formationName: '烈焰陣',
  cards: { kind: 'known', cards: [exampleCards[0]!] },
}

const base = {
  state: twoPlayerState,
  displayNames,
  anchorPlayer: 'alice',
  mode: 'live',
} satisfies Props
const fourPlayerPlayerViewProps = { ...base, state: fourPlayerState, anchorPlayer: 'alice' } satisfies Props
const fourPlayerObserverViewProps = { ...base, state: fourPlayerState, anchorPlayer: null } satisfies Props
const fourPlayerReplayPerspectiveProps = {
  ...base,
  state: fourPlayerReplayState,
  anchorPlayer: 'carol',
  mode: 'replay',
} satisfies Props
const livePublicForeignHandProps = { ...base, state: exposedForeignHandState, anchorPlayer: 'alice', mode: 'live' } satisfies Props
const liveTotemRulesProps = { ...base, state: totemState } satisfies Props
const multiModulePlayerDetailProps = { ...base, state: multiModulePlayerDetailState } satisfies Props
const replayTotemRulesProps = { ...base, state: totemState, mode: 'replay' } satisfies Props
const replayHandInspectionProps = { ...base, state: replayHandState, mode: 'replay' } satisfies Props
const personalDeckDiscardSummaryProps = { ...base, state: personalDeckState } satisfies Props
const terminalFormationProps = { ...base, state: terminalState, mode: 'live' } satisfies Props

const totemDisplay = ref(totemState)
function clearTotem() {
  totemDisplay.value = { ...totemDisplay.value, totems: [] }
}

const checkTwoPlayerLive = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByRole('region', { name: '五行戰鬥牌對戰桌' })).toBeVisible()
  expect(canvasElement.querySelectorAll('.team-hp-meter').length).toBe(2)
  const actingSeat = canvasElement.querySelector('.player-seat[aria-current="true"]')
  expect(actingSeat?.getAttribute('aria-label')).toContain('小華，對方')
  expect(actingSeat).toHaveAttribute('aria-current', 'true')
  expect(canvasElement.querySelector('.environment-chip')).toHaveTextContent(/水行/)
})

const checkFourPlayerPlayerView = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvasElement.querySelectorAll('.team-hp-meter').length).toBe(2)
  expect(canvasElement.querySelectorAll('.player-seat').length).toBe(4)
  const actingSeat = canvasElement.querySelector('.player-seat[aria-current="true"]')
  expect(actingSeat?.getAttribute('aria-label')).toContain('小華，對方')
  expect(actingSeat).toHaveAttribute('aria-current', 'true')
  if (!actingSeat) throw new Error('找不到目前回合的玩家座位')
  const actingStyle = window.getComputedStyle(actingSeat)
  expect(actingStyle.boxShadow).not.toBe('none')
  expect(canvasElement.querySelector('.seat-bottom')?.getAttribute('aria-label')).toContain('小明，我方')
})

const checkFourPlayerObserverView = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvasElement.querySelectorAll('.player-seat').length).toBe(4)
  expect(canvasElement.querySelector('.seat-bottom')?.getAttribute('aria-label')).toContain('小明，隊伍 1')
  expect(canvasElement.querySelector('.player-seat[aria-current="true"]')?.getAttribute('aria-label')).toContain('小華，隊伍 2')
})

const checkFourPlayerReplayPerspective = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByRole('region', { name: '重播戰場（唯讀）' })).toBeVisible()
  expect(canvasElement.querySelector('.seat-bottom')?.getAttribute('aria-label')).toContain('小美，我方')
  expect(canvasElement.querySelector('.player-seat[aria-current="true"]')?.getAttribute('aria-label')).toContain('小華，對方')
  await userEvent.click(canvas.getByRole('button', { name: '查看小明的詳細資訊' }))
  const page = within(canvasElement.ownerDocument.body)
  const detail = await page.findByRole('dialog', { name: '小明的對局資訊' })
  await waitFor(() => expect(detail).toBeVisible())
  const hand = within(detail).getByRole('region', { name: '重播手牌' })
  expect(within(hand).getByRole('img', { name: '火 3' })).toBeVisible()
})

const checkLivePublicForeignHand = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const page = within(canvasElement.ownerDocument.body)
  const handButton = canvas.getByRole('button', { name: /查看小華的公開手牌/ })
  expect(handButton).toHaveTextContent(/公開手牌/)
  expect(canvas.getByRole('button', { name: /手牌 3 張，2 張已知/ })).toBe(handButton)
  await userEvent.click(handButton)
  const dialog = await page.findByRole('dialog', { name: '小華的公開手牌 2 / 3' })
  await waitFor(() => expect(dialog).toBeVisible())
  expect(within(dialog).getByRole('img', { name: '火 3' })).toBeVisible()
  expect(within(dialog).getByRole('img', { name: '水 2' })).toBeVisible()
  expect(dialog.querySelectorAll('.hand-detail-cards .playing-card').length).toBe(2)
  await userEvent.click(within(dialog).getByRole('button', { name: '關閉詳情' }))
  await userEvent.click(canvas.getByRole('button', { name: '查看小明的詳細資訊' }))
  const ownDetail = await page.findByRole('dialog', { name: '小明的對局資訊' })
  await waitFor(() => expect(ownDetail).toBeVisible())
  const publicHand = within(ownDetail).getByRole('region', { name: '已公開手牌' })
  expect(within(publicHand).getByRole('img', { name: '水 2' })).toBeVisible()
  expect(within(publicHand).getAllByRole('img').length).toBe(1)
  expect(within(canvas.getByLabelText('小明的手牌')).getByRole('img', { name: '火 3' })).toBeVisible()
})

const checkLiveTotemRules = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const trigger = canvas.getByRole('button', { name: '查看小明的詳細資訊' })
  await userEvent.click(trigger)
  const page = within(canvasElement.ownerDocument.body)
  const detail = await page.findByRole('dialog', { name: '小明的對局資訊' })
  await waitFor(() => expect(detail).toBeVisible())
  const totem = within(detail).getByRole('button', { name: /^青角圖騰：/ })
  expect(totem).toHaveTextContent(/青角圖騰/)
  expect(totem.getAttribute('title')).toContain('防護罩不適用')
  await waitFor(() => expect(document.activeElement).toBe(within(detail).getByRole('button', { name: '關閉詳情' })))
  await userEvent.tab()
  expect(document.activeElement).toBe(totem)
  await userEvent.click(within(detail).getByRole('button', { name: '關閉詳情' }))
  expect(page.queryByRole('dialog', { name: '小明的對局資訊' })).toBe(null)
  await waitFor(() => expect(document.activeElement).toBe(trigger))
  await userEvent.click(canvas.getByRole('button', { name: '清除圖騰（情境控制）' }))
  await userEvent.click(trigger)
  const updated = await page.findByRole('dialog', { name: '小明的對局資訊' })
  expect(within(updated).queryByRole('button', { name: /^青角圖騰：/ })).toBe(null)
  await userEvent.click(within(updated).getByRole('button', { name: '關閉詳情' }))
})

const checkMultiModulePlayerDetail = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const page = within(canvasElement.ownerDocument.body)
  const aliceTrigger = canvas.getByRole('button', { name: '查看小明的詳細資訊' })
  await userEvent.click(aliceTrigger)
  const aliceDetail = await page.findByRole('dialog', { name: '小明的對局資訊' })
  await waitFor(() => expect(aliceDetail).toBeVisible())
  const aliceFacts = aliceDetail.querySelector('.player-detail-facts')
  if (!aliceFacts) throw new Error('玩家詳情應顯示資料清單')
  expect(aliceFacts).toHaveTextContent(/金星‧太白/)
  expect(aliceFacts).toHaveTextContent(/火、木/)
  expect(aliceFacts).toHaveTextContent(/火精靈・靈力 2 \/ 6/)
  expect(aliceFacts).toHaveTextContent(/青角圖騰/)
  expect(aliceFacts).toHaveTextContent(/木 1/)
  expect(aliceFacts).toHaveTextContent(/2 張/)
  expect(aliceFacts).toHaveTextContent(/尋墨客/)
  expect([...aliceFacts.querySelectorAll('dt')].some(label => label.textContent === '牌堆中的公開牌')).toBe(true)
  const professionHeading = within(aliceDetail).getByRole('heading', { name: '職業能力' })
  const abilities = within(professionHeading.parentElement!).getAllByRole('listitem')
  expect(abilities.map(ability => ability.textContent)).toEqual(['觀星', '借勢'])
  expect(within(aliceDetail).queryByRole('region', { name: '已公開手牌' })).not.toBeInTheDocument()
  const aliceStatuses = aliceDetail.querySelector('.player-detail-statuses')
  if (!aliceStatuses) throw new Error('玩家詳情應顯示狀態清單')
  expect(aliceStatuses).toHaveTextContent(/烈風暴雨/)
  expect(aliceStatuses).toHaveTextContent(/江湖狀態：千鋒/)
  expect(aliceStatuses).toHaveTextContent(/順風 · 0\/1/)
  expect(aliceStatuses).toHaveTextContent(/調律牌 · 水 2/)
  expect(aliceStatuses).toHaveTextContent(/迴響 · 徵調‧戰火 · 第 5 回合/)
  expect(aliceStatuses).toHaveTextContent(/流水 · 2 層/)
  expect(aliceStatuses).toHaveTextContent(/烈焰陣/)
  expect(aliceStatuses).toHaveTextContent(/植土/)
  expect(aliceStatuses.textContent?.match(/江湖狀態：千鋒/g)?.length).toBe(1)

  await userEvent.click(within(aliceDetail).getByRole('button', { name: '關閉詳情' }))
  const bobTrigger = canvas.getByRole('button', { name: '查看小華的詳細資訊' })
  await userEvent.click(bobTrigger)
  const bobDetail = await page.findByRole('dialog', { name: '小華的對局資訊' })
  await waitFor(() => expect(bobDetail).toBeVisible())
  const bobFacts = bobDetail.querySelector('.player-detail-facts')
  if (!bobFacts) throw new Error('玩家詳情應顯示資料清單')
  expect(bobFacts).toHaveTextContent(/覆蓋牌/)
  const bobFactLabels = [...bobFacts.querySelectorAll('dt')].map(label => label.textContent)
  expect(bobFactLabels).not.toContain('星辰')
  expect(bobFactLabels).not.toContain('精靈')
  expect(bobFactLabels).not.toContain('圖騰')
  expect(bobFactLabels).not.toContain('牌堆中的公開牌')
  expect(bobFacts.textContent).not.toContain('木 2')
})

const checkReplayTotemRules = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const trigger = canvas.getByRole('button', { name: '查看小明的詳細資訊' })
  await userEvent.click(trigger)
  const page = within(canvasElement.ownerDocument.body)
  const detail = await page.findByRole('dialog', { name: '小明的對局資訊' })
  await waitFor(() => expect(detail).toBeVisible())
  const totem = within(detail).getByRole('button', { name: /^青角圖騰：/ })
  expect(totem).toHaveTextContent(/青角圖騰/)
  expect(totem.getAttribute('title')).toContain('防護罩不適用')
  await waitFor(() => expect(document.activeElement).toBe(within(detail).getByRole('button', { name: '關閉詳情' })))
  await userEvent.tab()
  expect(document.activeElement).toBe(totem)
  await userEvent.click(within(detail).getByRole('button', { name: '關閉詳情' }))
  expect(page.queryByRole('dialog', { name: '小明的對局資訊' })).toBe(null)
  await waitFor(() => expect(document.activeElement).toBe(trigger))
  await userEvent.click(canvas.getByRole('button', { name: '清除圖騰（情境控制）' }))
  await userEvent.click(trigger)
  const updated = await page.findByRole('dialog', { name: '小明的對局資訊' })
  expect(within(updated).queryByRole('button', { name: /^青角圖騰：/ })).toBe(null)
  await userEvent.click(within(updated).getByRole('button', { name: '關閉詳情' }))
})

const checkReplayHandInspection = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  expect(canvasElement.querySelectorAll('.player-seat').length).toBe(2)
  const actingSeat = canvasElement.querySelector('.player-seat[aria-current="true"]')
  expect(actingSeat?.getAttribute('aria-label')).toContain('小華')
  expect(canvas.getByText('效果 1')).toBeVisible()
  const handButton = canvasElement.querySelector<HTMLButtonElement>('.player-seat[aria-current="true"] .compact-hand-button')
  if (!handButton) throw new Error('缺少重播手牌檢視按鈕')
  expect(handButton).toHaveTextContent(/公開手牌/)
  await userEvent.click(handButton)
  const page = within(canvasElement.ownerDocument.body)
  const dialog = await page.findByRole('dialog', { name: '小華的手牌 1' })
  await waitFor(() => expect(dialog).toBeVisible())
  expect(within(dialog).getByRole('img', { name: '火 3' })).toBeVisible()
  expect(canvasElement.ownerDocument.body.querySelectorAll('.hand-detail-cards .playing-card').length).toBe(1)
})

const checkPersonalDeckDiscardSummary = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvasElement.querySelectorAll('.seat-discard-control').length).toBe(2)
  expect(canvasElement.querySelectorAll('.seat-top .seat-discard-control').length).toBe(1)
  expect(canvasElement.querySelectorAll('.seat-bottom .seat-discard-control').length).toBe(1)
  expect(canvasElement.querySelector('.seat-top .discard-deck-count')).toHaveTextContent(/^庫\s*10$/)
  expect(canvasElement.querySelector('.seat-top .discard-ribbon')).toHaveTextContent(/^棄牌\s*0$/)
  expect(canvas.getByRole('img', { name: '火 3' })).toBeVisible()
  expect(canvasElement.querySelectorAll('.featured-discard-card').length).toBe(1)
  expect(canvasElement.querySelectorAll('.shared-discard-dock').length).toBe(0)

  const formation = canvasElement.querySelector('.formation-field')!.getBoundingClientRect()
  const overlapsFormation = [...canvasElement.querySelectorAll('.seat-discard-control')].some((pile) => {
    const box = pile.getBoundingClientRect()
    return box.left < formation.right
      && box.right > formation.left
      && box.top < formation.bottom
      && box.bottom > formation.top
  })
  expect(overlapsFormation).toBe(false)
})

const checkTerminalFormation = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const resultPanel = canvasElement.querySelector<HTMLElement>('.formation-field .result-panel')
  if (!resultPanel) throw new Error('終局結算應顯示在陣法區')
  await waitFor(() => expect(resultPanel).toBeVisible())
  expect(canvasElement.querySelectorAll('.board-center > .result-panel').length).toBe(0)
  expect(canvasElement.querySelectorAll('.formation-field-heading').length).toBe(0)
  expect(canvas.getByRole('heading', { name: '我方 勝利' })).toBeVisible()
  expect(canvas.getByText('對方 的生命值歸零')).toBeVisible()
  const result = within(resultPanel)
  expect(result.getByText('最後行動 · 小明', { exact: true })).toBeVisible()
  expect(result.getByText('烈焰陣', { exact: true })).toBeVisible()
  expect(canvasElement.querySelectorAll('.formation-field .formation-card').length).toBe(1)
  expect(canvasElement.textContent).not.toContain('先手')
  expect(canvas.getByRole('button', { name: '返回房間' })).toBeVisible()
  expect(canvas.getByRole('button', { name: '返回房間' })).toHaveClass('primary-button')
})
</script>

<art title="戰場棋盤" category="對局" tags="battlefield,totem-rules">
  <variant name="two-player-live" default :play="checkTwoPlayerLive">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="base" />
    </div>
  </variant>
  <variant name="four-player-player-view" :play="checkFourPlayerPlayerView">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="fourPlayerPlayerViewProps" />
    </div>
  </variant>
  <variant name="four-player-observer-view" :play="checkFourPlayerObserverView">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="fourPlayerObserverViewProps" />
    </div>
  </variant>
  <variant name="four-player-replay-perspective" :play="checkFourPlayerReplayPerspective">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="fourPlayerReplayPerspectiveProps" />
    </div>
  </variant>
  <variant name="live-public-foreign-hand" :play="checkLivePublicForeignHand">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="livePublicForeignHandProps" />
    </div>
  </variant>
  <variant name="live-totem-rules" :play="checkLiveTotemRules">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <button type="button" style="position: fixed; top: 8px; right: 8px; z-index: 100" @click="clearTotem">清除圖騰（情境控制）</button>
      <BattlefieldBoard v-bind="liveTotemRulesProps" :state="totemDisplay" />
    </div>
  </variant>
  <variant name="multi-module-player-detail" :play="checkMultiModulePlayerDetail">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="multiModulePlayerDetailProps" />
    </div>
  </variant>
  <variant name="replay-totem-rules" :play="checkReplayTotemRules">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <button type="button" style="position: fixed; top: 8px; right: 8px; z-index: 100" @click="clearTotem">清除圖騰（情境控制）</button>
      <BattlefieldBoard v-bind="replayTotemRulesProps" :state="totemDisplay" />
    </div>
  </variant>
  <variant name="replay-hand-inspection" :play="checkReplayHandInspection">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="replayHandInspectionProps" />
    </div>
  </variant>
  <variant name="personal-deck-discard-summary" :play="checkPersonalDeckDiscardSummary">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="personalDeckDiscardSummaryProps" />
    </div>
  </variant>
  <variant name="terminal-formation" :play="checkTerminalFormation">
    <div style="width: 100%; height: 100vh; min-height: 560px">
      <BattlefieldBoard v-bind="terminalFormationProps">
        <template #result-actions><button class="primary-button" type="button">返回房間</button></template>
      </BattlefieldBoard>
    </div>
  </variant>
</art>
