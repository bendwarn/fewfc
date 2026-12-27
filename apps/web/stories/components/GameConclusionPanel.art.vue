<script setup lang="ts">
import GameConclusionPanel from '../../app/components/GameConclusionPanel.vue'
import { createExampleGameState } from '../fixtures/components'
import { createConclusionState } from '../fixtures/conclusion'
import { within } from '@testing-library/dom'

defineArt(GameConclusionPanel)

type Props = InstanceType<typeof GameConclusionPanel>['$props']

const state = createExampleGameState()
state.status = 'Finished'
state.gameConclusion = {
  outcome: { type: 'winner', team: state.players[0]!.team },
  causes: [{ type: 'teamHpDepleted', teams: [state.players[1]!.team] }],
}

const base = {
  state,
  teamLabel: team => team === state.players[0]!.team ? '甲隊' : '乙隊',
  playerLabel: player => player === 'alice' ? '小明' : '小華',
} satisfies Props
const drawProps = { ...base, state: createConclusionState('draw') } satisfies Props
const hiddenCardsProps = { ...base, state: createConclusionState('hidden') } satisfies Props

const unknownRuleState = createConclusionState('direct')

unknownRuleState.gameConclusion!.causes = [{ type: 'directVictory', team: state.players[0]!.team, rule: 'future-rule' }]
const unknownDirectVictoryProps = { ...base, state: unknownRuleState } satisfies Props

const checkHiddenCards = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByText('1 張蓋牌')).toBeVisible()
  expect(canvas.getAllByRole('img').length).toBe(1)
  expect(canvas.getByRole('img', { name: '火 1' })).toBeVisible()
})

const checkUnknownDirectVictory = definePlay(async ({ canvasElement, expect }) => {
  expect(within(canvasElement).getByText('甲隊 達成直接勝利條件')).toBeVisible()
})
</script>

<art title="結算面板" category="對局" tags="conclusion">
  <variant name="team-victory" default>
    <GameConclusionPanel v-bind="base" />
  </variant>
  <variant name="draw">
    <GameConclusionPanel v-bind="drawProps" />
  </variant>
  <variant name="hidden-cards" :play="checkHiddenCards">
    <GameConclusionPanel v-bind="hiddenCardsProps" />
  </variant>
  <variant name="unknown-direct-victory" :play="checkUnknownDirectVictory">
    <GameConclusionPanel v-bind="unknownDirectVictoryProps" />
  </variant>
</art>
