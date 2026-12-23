import type { GameRoomResponse } from '../../shared/game-room'
import type { PlayableAction, PublicCard, SecretStrategyOption } from '~/types/fewfc'
import { createExampleGameState, createFourPlayerGameState, exampleCards } from './components'
import { createConclusionState } from './conclusion'

export type RoomPageScenario = 'actions' | 'discard' | 'initial-pouch' | 'chain' | 'card-choice' | 'pouch-ability'
  | 'full-waiting' | 'guest-waiting' | 'observer-waiting'
  | 'waiting-choice' | 'timed-waiting' | 'timed-preparation' | 'timed-playing' | 'named-computer'
  | 'mobile-battle' | 'mobile-battle-status' | 'mobile-battle-finished'

const formation: PlayableAction = {
  type: 'performFormation', commandRole: 'action', id: 'confluence:imprisoning-array', name: '禁錮法陣', category: 'Spell',
  cards: [1], starSubstitution: null, matchOption: null,
  detail: { consequences: [{ type: 'immediateEffect', certainty: 'guaranteed', effect: {
    type: 'resolveFormationEffect', effect: { type: 'preventOtherPlayersFromActingOrDrawing', durationTurns: 1 },
  } }] },
}

export function createRoomPageFixture(scenario: RoomPageScenario = 'actions') {
  const mobileBattle = scenario.startsWith('mobile-battle')
  const hasNamedComputers = scenario === 'named-computer' || mobileBattle
  const fullRoom = scenario === 'full-waiting' || scenario === 'guest-waiting' || scenario === 'observer-waiting'
  const state = hasNamedComputers || fullRoom ? createFourPlayerGameState() : createExampleGameState()
  state.status = 'InProgress'
  state.currentPlayer = 'alice'
  state.phase = 'Action'
  state.environment = 'Wood'
  state.turnNumber = 1
  if (scenario === 'discard') {
    state.discard = exampleCards.slice(0, 2)
    state.lastCompletedTurnDiscards = [{ player: 'bob', card: exampleCards[0]!, turnNumber: 1 }]
  }
  if (!hasNamedComputers && !fullRoom) {
    state.hands = [{ player: 'alice', cards: { kind: 'known', cards: exampleCards } }, { player: 'bob', cards: { kind: 'hidden', count: 3 } }]
  }
  const deckCards: PublicCard[] = [
    { id: 21, label: '金 2', element: 'Metal', level: 2, secretStrategies: [] },
    { id: 24, label: '木 3', element: 'Wood', level: 3, secretStrategies: [] },
  ]
  state.playerDecks = [{ player: 'alice', cards: { kind: 'known', cards: deckCards } }, { player: 'bob', cards: { kind: 'hidden', count: 24 } }]
  const choosingInitialPouch = scenario === 'initial-pouch' || scenario === 'timed-preparation'
  if (choosingInitialPouch) {
    state.status = 'Preparing'
    state.initialPouchSelection = { remainingPlayers: ['alice', 'bob'] }
  }
  if (scenario === 'chain') {
    const option: SecretStrategyOption = {
      type: 'sheepStealing', sourceCard: 24,
      detail: { consequences: [{ type: 'immediateEffect', certainty: 'guaranteed', effect: { type: 'triggerSecretStrategy', effect: 'swapDeckAndDiscard' } }] },
    }
    state.pendingChoice = { visibility: 'visible', choiceId: 1, player: 'alice', reason: { type: 'chain' }, choice: {
      type: 'chain', pouchOwners: ['alice'], deckCards, strategyOptions: [option],
    } }
  }
  if (scenario === 'card-choice') {
    state.pendingChoice = { visibility: 'visible', choiceId: 2, player: 'alice', reason: { type: 'turnDrawDiscard' }, choice: {
      type: 'card', cards: exampleCards, minimum: 1, maximum: 1, canDecline: false,
    } }
  }
  if (scenario === 'waiting-choice') {
    state.pendingChoice = { visibility: 'hidden', player: 'bob', reason: { type: 'turnDrawDiscard' } }
  }
  const playableActions: PlayableAction[] = []
  if (scenario === 'pouch-ability') {
    state.pouches = [{ owner: 'alice', card: deckCards[0]! }]
    playableActions.push({ type: 'triggerSecretStrategy', commandRole: 'activeEffect', option: {
      type: 'noInput', sourceCard: 21, strategy: 'GoldenCicada',
      detail: { consequences: [{ type: 'immediateEffect', certainty: 'guaranteed', effect: { type: 'triggerSecretStrategy', effect: 'protectTriggeringPlayer' } }] },
    } })
  }
  const response: GameRoomResponse = {
    gameId: 'story-room', state, playableActions, interaction: { canChooseInitialPouch: choosingInitialPouch },
    metadata: {
      schemaVersion: 5, gameId: 'story-room', gameInstanceId: 'story-game', name: '故事對局', access: 'public', capacity: 2,
      ruleVersion: '5.16', ruleset: 'fewfc-base', enabledRuleModules: [], players: ['alice', 'bob'], observers: [], status: 'Active',
      createdAt: '2026-10-25T00:00:00Z', updatedAt: '2026-10-25T00:00:00Z',
      members: ['alice', 'bob'].map((player, index) => ({ player, userId: index === 0 ? 'player-story' : 'player-bob', displayName: index === 0 ? '小明' : '小華', owner: index === 0, ready: true, connected: true })),
    },
    battleRecord: { preparation: { entries: [] }, turns: [{ turnNumber: 1, title: '第 1 回合・小明', entries: [{ id: 'start', title: '回合開始', summary: '選擇本回合的行動。' }] }] },
  }
  if (hasNamedComputers) {
    response.metadata.capacity = 4
    response.metadata.players = state.turnOrder
    response.metadata.members = response.metadata.members.filter(member => member.owner)
    response.metadata.computerPlayers = ['bob', 'carol', 'dave']
    response.metadata.computerPlayerNames = { bob: '葉知弦', carol: '聞溪', dave: '梁星渡' }
  }
  if (mobileBattle) {
    const hand: PublicCard[] = [
      exampleCards[2]!, exampleCards[1]!,
      { id: 4, element: 'Fire', level: 4, label: '火 4', secretStrategies: [] },
      { id: 5, element: 'Water', level: 5, label: '水 5', secretStrategies: [] },
      { id: 6, element: 'Metal', level: 5, label: '金 5', secretStrategies: [] },
    ]
    state.turnNumber = 6
    state.phase = 'ActiveEffects'
    state.environment = null
    state.hp = [{ team: 'sun', hp: 226 }, { team: 'moon', hp: 244 }]
    state.initialHp = state.hp.map(({ team }) => ({ team, hp: 250 }))
    if (scenario === 'mobile-battle-status' || scenario === 'mobile-battle-finished') {
      state.teamStars = [{ team: 'sun', star: 'Wood' }, { team: 'moon', star: 'Metal' }]
      state.spirits = [
        { player: 'alice', spirit: 'Water', power: 4 },
        { player: 'bob', spirit: 'Fire', power: 2 },
        { player: 'dave', spirit: 'Earth', power: 6 },
      ]
    }
    response.metadata.members[0]!.displayName = 'YunShan'
    response.metadata.computerPlayerNames = { bob: '溫映星', carol: '喬觀瀾', dave: '梁星渡' }
    state.hands[0]!.cards = { kind: 'known', cards: hand }
    state.hands[3]!.cards = { kind: 'partiallyKnown', cards: [null, null, null, { ...deckCards[0]!, id: 26 }] }
    state.professions = state.turnOrder.map(player => ({ player, id: 'story', name: player === 'alice' ? '晴風士' : '暗行者', abilities: [] }))
    state.playerDiscards = state.turnOrder.map((player, i) => ({ player, cards: [{ ...hand[i]!, id: i + 10 }] }))
    state.lastCompletedTurnDiscards = state.playerDiscards.map(({ player, cards }, i) => ({ player, card: cards[0]!, turnNumber: i + 2 }))
    state.previousTurnFormation = {
      player: 'dave', formationId: 'triple-water', formationName: '洄水',
      cards: { kind: 'known', cards: [1, 2, 5].map(level => ({
        id: level + 30, label: `水 ${level}`, element: 'Water', level, secretStrategies: [],
      })) },
    }
    state.pouches = [{ owner: 'alice', card: { id: 25, element: 'Earth', level: 5, label: '土 5', secretStrategies: [] } }]
    for (const strategy of ['LureTheTigerAway', 'Retreat'] as const) {
      playableActions.push({ type: 'triggerSecretStrategy', commandRole: 'activeEffect', option: {
        type: 'noInput', sourceCard: 25, strategy, detail: { consequences: [] },
      } })
    }
    playableActions.push({ type: 'retrievePreviousTurnDiscard', commandRole: 'activeEffect', detail: null })
    response.battleRecord.turns = [{ turnNumber: 6, title: '第 6 回合', entries: [{ id: 'action', title: '作出選擇', summary: '木 1 移動到新的區域。' }] }]
    if (scenario === 'mobile-battle-finished') {
      response.metadata.status = 'Finished'
      state.status = 'Finished'
      state.hp[1]!.hp = 0
      state.gameConclusion = { outcome: { type: 'winner', team: 'sun' }, causes: [{ type: 'teamHpDepleted', teams: ['moon'] }] }
      state.terminalResolution = createConclusionState('victory', true).terminalResolution
      response.playableActions = []
      response.battleRecord.turns[0]!.entries.push({ id: 'end', title: '戰局結束', summary: '對方的生命值歸零。' })
    }
  }
  if (fullRoom) {
    response.metadata.capacity = 4
    response.metadata.name = '週末四人切磋賽，歡迎好友一起組隊測試新規則'
    response.metadata.access = 'private'
    response.metadata.players = state.turnOrder
    response.metadata.members = state.turnOrder.map((player, i) => ({
      player, displayName: ['小明', '來自遠方冰雪之城的神秘高手小華', '小青', '逐風而行穿越山海的沙漠旅人阿青'][i]!,
      userId: i === 0 ? 'player-story' : player, owner: i === 0, ready: true, connected: true,
    }))
    response.metadata.observers = Array.from({ length: 7 }, (_, i) => ({
      userId: `watcher-${i}`, displayName: `候補玩家 ${i + 1}`, connected: i !== 2,
    }))
    if (scenario === 'full-waiting') {
      response.invitation = { roomCode: 'FD523K', inviteToken: 'story' }
      response.savableReplay = { replayId: 'last-round', sourceGameId: 'last-game', finishedAt: response.metadata.createdAt }
    }
    if (scenario === 'guest-waiting') response.lockedDeckName = '五行均衡預組'
  }
  if (fullRoom || scenario === 'timed-waiting' || scenario === 'timed-preparation' || scenario === 'timed-playing') {
    response.metadata.operationTimeLimitSeconds = 60
    if (fullRoom || scenario === 'timed-waiting') {
      response.metadata.status = 'Waiting'
      delete response.metadata.gameInstanceId
      state.status = 'Preparing'
      state.currentPlayer = null
      state.turnNumber = 0
    } else {
      if (!choosingInitialPouch) state.phase = 'ActiveEffects'
      response.operationClock = {
        players: choosingInitialPouch ? ['alice', 'bob'] : ['alice'],
        deadlineMs: 158_000,
        serverTimeMs: 100_000,
      }
    }
  }
  return { response, offeredActions: [formation] }
}
