import { registerEndpoint, type EndpointStory } from '@storybook-vue/nuxt'
import { fn } from 'storybook/test'
import { storyRequest } from './request'
import catalog from './rules-catalog.json'
import { createExampleGameState, exampleCards } from './components'
import { createCompetitionAnnouncementFixture } from '../../tests/fixtures/competition-announcement'
import { tournamentPreview } from './tournament-preview'
import { createConclusionState } from './conclusion'

export type PageScenario = 'normal' | 'empty' | 'error' | 'finished'
export const deleteReplay = fn<(id: string) => void>()

export function setupPageFixture(story: EndpointStory, scenario: PageScenario = 'normal') {
  deleteReplay.mockClear()
  let replays = ['青木試陣', '好友切磋'].map((roomName, index) => ({ replayId: `replay-${index}`, sourceGameId: `game-${index}`, roomName, players: [{ player: 'alice', displayName: '小明' }, { player: 'bob', displayName: '小華' }], finishedAt: '2026-10-23 14:30', savedAt: '2026-10-23 14:30', result: { status: 'Finished' } }))
  const state = createExampleGameState()
  state.status = 'InProgress'
  state.environment = 'Wood'
  state.phase = 'Action'
  state.currentPlayer = 'alice'
  state.hands = [{ player: 'alice', cards: { kind: 'known', cards: exampleCards } }, { player: 'bob', cards: { kind: 'hidden', count: 4 } }]
  const announcement = createCompetitionAnnouncementFixture({ teamSize: 1, initialHp: 200, registrationDeadline: 1_820_000_040_000, checkInDeadline: 1_820_003_640_000 })
  registerEndpoint(story, '/api/auth-capabilities', () => ({ providers: { google: true, github: true } }))
  registerEndpoint(story, '/api/deck', async event => {
    if (scenario === 'error') return new Response(null, { status: 400 })
    const request = storyRequest(event)
    const deck = request.method === 'PUT' ? await request.json() : catalog.deckComposition.personalDeck.preconstructed
    return { source: 'preconstructed', deck }
  })
  registerEndpoint(story, '/api/account/auth-methods', () => ({
    providers: { google: true, github: true }, accounts: [{ id: 'credential', providerId: 'credential' }, { id: 'google', providerId: 'google' }], isAnonymous: false, canUpgrade: false,
  }))
  registerEndpoint(story, '/api/account/unlink', () => ({}))
  registerEndpoint(story, '/api/replays', () => {
    if (scenario === 'error') return new Response(null, { status: 400 })
    return { replays: scenario === 'empty' ? [] : replays }
  })
  for (const { replayId } of replays) {
    registerEndpoint(story, `/api/replays/${replayId}`, event => {
      const request = storyRequest(event)
      if (request.method === 'DELETE') {
        deleteReplay(replayId)
        replays = replays.filter(replay => replay.replayId !== replayId)
        return {}
      }
      const step = Math.min(8, Number(new URL(request.url).searchParams.get('step') ?? 0))
      if (scenario === 'finished' && step === 8) {
        const finalState = createConclusionState()
        return { currentStep: 8, totalSteps: 8, state: finalState, firstPlayer: 'alice', players: [{ player: 'alice', displayName: '小明' }, { player: 'bob', displayName: '小華' }], battleRecord: { preparation: { entries: [] }, turns: [{ turnNumber: 8, title: '第 8 回合 · 小明', entries: [{ id: 'last-formation', title: '施展烈焰陣' }, { id: 'conclusion', title: '我方勝利', summary: '對方的生命值歸零。' }] }] } }
      }
      return { currentStep: step, totalSteps: 8, state: { ...structuredClone(state), turnNumber: Math.floor(step / 2) + 1 }, firstPlayer: 'alice', players: [{ player: 'alice', displayName: '小明' }, { player: 'bob', displayName: '小華' }], battleRecord: { preparation: { entries: [{ id: 'ready', title: '對局準備完成' }] }, turns: [{ turnNumber: 1, title: '第 1 回合 · 小明', entries: [{ id: 'turn-1', title: '進行回合抽牌', summary: '選擇一張卡牌捨棄。' }] }] } }
    })
  }
  const competition = '/api/competitions/competition-a'
  registerEndpoint(story, competition + '/commands', () => ({ competitionId: 'competition-a', revision: 2, projection: { ok: true, operation: 'registrationView', public: { announcement, lifecycle: 'open', revision: 2, teams: [{ teamId: 'team-a', captain: 'captain-a', members: ['captain-a'], rosterVersion: 1, confirmedMembers: ['captain-a'], status: 'registered', exclusionReasons: [] }] } } }))
  registerEndpoint(story, competition + '/reviews', () => null)
  registerEndpoint(story, competition + '/referees', () => ({ desk: null }))
  registerEndpoint(story, competition + '/tournament', () => tournamentPreview())
}
