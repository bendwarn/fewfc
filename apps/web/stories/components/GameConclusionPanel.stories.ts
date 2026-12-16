import preview from '../../.storybook/preview'
import GameConclusionPanel from '~/components/GameConclusionPanel.vue'
import { createExampleGameState } from '../fixtures/components'
import { createConclusionState } from '../fixtures/conclusion'
import { expect, within } from 'storybook/test'

const state = createExampleGameState()
state.status = 'Finished'
state.gameConclusion = {
  outcome: { type: 'winner', team: state.players[0]!.team },
  causes: [{ type: 'teamHpDepleted', teams: [state.players[1]!.team] }],
}

const meta = preview.meta({
  title: '對局/結算面板',
  component: GameConclusionPanel,
  tags: ['autodocs', 'conclusion'],
  args: {
    state,
    teamLabel: team => team === state.players[0]!.team ? '甲隊' : '乙隊',
    playerLabel: player => player === 'alice' ? '小明' : '小華',
  },
})

export const TeamVictory = meta.story()
export const Draw = meta.story({ args: { state: createConclusionState('draw') } })
export const HiddenCards = meta.story({
  args: { state: createConclusionState('hidden') },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByText('1 張蓋牌')).toBeVisible()
    await expect(canvas.getAllByRole('img')).toHaveLength(1)
    await expect(canvas.getByRole('img', { name: '火 1' })).toBeVisible()
  },
})
const unknownRuleState = createConclusionState('direct')
unknownRuleState.gameConclusion!.causes = [{ type: 'directVictory', team: state.players[0]!.team, rule: 'future-rule' }]
export const UnknownDirectVictory = meta.story({
  args: { state: unknownRuleState },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText('甲隊 達成直接勝利條件')).toBeVisible()
  },
})
