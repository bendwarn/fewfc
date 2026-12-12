import type { Meta, StoryObj } from '@storybook/vue3-vite'
import CompetitionReview from '~/components/CompetitionReview.vue'
import { configurePage } from '../../.storybook/mocks/page-runtime'

const meta = {
  title: '競賽/交手複核',
  component: CompetitionReview,
  args: { competitionId: 'cup' },
} satisfies Meta<typeof CompetitionReview>
export default meta

export const CrossStage: StoryObj<typeof meta> = {
  render: args => ({
    components: { CompetitionReview },
    setup() {
      const teams = ['6a12f516-6de7-4c3e-a7a1-915374e771f7', '9e86af56-7b0d-455c-a17f-f07fe72ed613']
      const choice = { stageId: '初賽', matchId: 'stage-1-g0-r1-m1', teams, gameNumber: null,
        result: { type: 'win', winnerId: teams[0], loserId: teams[1], winnerGames: 1, loserGames: 0 } }
      const stage = (version: number) => ({ stageId: '決賽',
        seeds: [{ teamId: teams[version], seed: 3 }],
        sources: [{ sourceStageId: '初賽', source: { type: 'uniqueStandingRank', rank: 1 }, destinationSeed: 3, teamId: teams[version] }],
        pairs: [{ matchId: 'stage-2-g' + version + '-r1-m1', roundNumber: 1, teams, started: false }] })
      configurePage({ fetch: (_, options) => options?.body?.preview
        ? { ...options.body.preview, previewId: 'a'.repeat(64), impacts: [{ before: stage(0), after: stage(1) }] }
        : { competitionId: 'cup', choices: [choice], history: [], announcements: [], revision: 9 } })
      return { args }
    },
    template: '<CompetitionReview v-bind="args" />',
  }),
}
