import type {
  PlayerId,
  PublicCardRefs,
  PublicGameState,
  PublicLastCompletedTurnDiscard,
  TeamId,
  TeamHp,
} from '../types/fewfc'

type BattlefieldPileState = Pick<PublicGameState,
  | 'deckCount'
  | 'discard'
  | 'playerDecks'
  | 'playerDiscards'
  | 'lastCompletedTurnDiscards'
  | 'turnNumber'>

export interface PresentedPileCounts {
  deck: number
  discard: number
}

export function publicCardRefCount(cards: PublicCardRefs | undefined): number {
  if (!cards) return 0
  return cards.kind === 'hidden' ? cards.count : cards.cards.length
}

export function personalPileCounts(
  state: BattlefieldPileState,
  player: PlayerId,
): PresentedPileCounts {
  return {
    deck: publicCardRefCount(state.playerDecks.find(entry => entry.player === player)?.cards),
    discard: state.playerDiscards.find(entry => entry.player === player)?.cards.length ?? 0,
  }
}

export function sharedPileCounts(state: BattlefieldPileState): PresentedPileCounts {
  return {
    deck: state.deckCount ?? 0,
    discard: state.discard.length,
  }
}

export function lastCompletedTurnDiscardForPlayer(
  state: BattlefieldPileState,
  player: PlayerId,
): PublicLastCompletedTurnDiscard | null {
  return state.lastCompletedTurnDiscards.find(entry => entry.player === player) ?? null
}

export function latestSharedTurnDiscard(
  state: BattlefieldPileState,
): PublicLastCompletedTurnDiscard | null {
  const latestCompletedTurn = state.turnNumber - 1
  if (latestCompletedTurn < 0) return null
  return state.lastCompletedTurnDiscards.find(
    entry => entry.turnNumber === latestCompletedTurn,
  ) ?? null
}

export function gameResultText(state: PublicGameState, teamLabel: (team: TeamId) => string): string {
  const conclusion = state.gameConclusion
  if (conclusion?.outcome.type === 'winner') {
    return `${teamLabel(conclusion.outcome.team)} 勝利`
  }

  if (conclusion?.outcome.type === 'draw') return '平局'

  if (state.fiveStarAlignment) {
    return `五星連珠 · ${teamLabel(state.fiveStarAlignment.team)} 勝利`
  }

  if (state.winnerTeam) return `${teamLabel(state.winnerTeam)} 勝利`

  const aliveTeams = state.hp.filter((entry) => entry.hp > 0)
  if (aliveTeams.length === 1) return `${teamLabel(aliveTeams[0]!.team)} 勝利`

  return '戰局結束'
}

export function battleHpLabel(team: TeamId, index: number, ownTeam?: TeamId) {
  if (!ownTeam) return `第 ${index + 1} 隊`
  return team === ownTeam ? '我方' : '對方'
}

export function battleHpChanges(
  previous: readonly TeamHp[],
  current: Pick<PublicGameState, 'hp' | 'players'>,
  viewer: PlayerId,
) {
  const ownTeam = current.players.find(player => player.id === viewer)?.team
  return current.hp.flatMap(({ team, hp }, index) => {
    const before = previous.find(entry => entry.team === team)
    if (!before || before.hp === hp) return []
    const label = battleHpLabel(team, index, ownTeam)
    return [{ team, label, delta: hp - before.hp }]
  })
}
