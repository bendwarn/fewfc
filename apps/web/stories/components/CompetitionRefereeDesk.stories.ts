import type { Meta, StoryObj } from '@storybook/vue3-vite'
import CompetitionRefereeDesk from '~/components/CompetitionRefereeDesk.vue'
import { configurePage } from '../../.storybook/mocks/page-runtime'

const meta = {
  title: '競賽/裁判席',
  component: CompetitionRefereeDesk,
  args: { organizerId: 'owner', sessionUserId: 'owner', competitionId: 'cup', busy: false },
} satisfies Meta<typeof CompetitionRefereeDesk>
export default meta

export const Live: StoryObj<typeof meta> = {
  render: args => ({
    components: { CompetitionRefereeDesk },
    setup() {
      const teams = ['6a12f516-6de7-4c3e-a7a1-915374e771f7', '9e86af56-7b0d-455c-a17f-f07fe72ed613']
      const game = { gameId: 'game', gameNumber: 2 }
      const scope = { competitionId: 'cup', matchId: 'stage-online-g0-r1-m1' }
      const window = { type: 'action', team: teams[0], turn: 1 }
      let matchRevision = 3
      let paused = false
      configurePage({ fetch: (url, options) => {
        if (url.endsWith('/referees')) return { desk: {
          competitionId: 'cup', organizerId: 'owner', refereeIds: [], revision: 9, history: [],
          matches: [{ matchId: scope.matchId, ...game, teams, matchRevision, pauseConfirmed: paused }],
        } }
        if (url.endsWith('/clock')) return { ...scope, game, matchRevision, matchStatus: 'open',
          clock: { sampledAtMs: 10_000, awaitingAuthority: false, running: paused ? null : window,
            paused: paused ? window : null, teams: teams.map(team => ({
              team, mainTimeRemainingMs: 119_500, byoyomiTimeRemainingMs: 10_000, byoyomiActive: false,
            })) } }
        const { action, commandId, loserId } = options.body
        matchRevision++
        const ack = { ...scope, matchRevision, commandId, idempotent: false }
        if (url.endsWith('/clock-control')) {
          paused = action === 'pause'
          return { ...ack, action, nextClockDeadlineMs: null }
        }
        if (url.endsWith('/forfeit')) return { ...ack,
          result: { type: 'forfeit', loserId, winnerId: teams.find(id => id !== loserId) } }
        throw new Error('未知裁判席請求')
      } })
      return { args }
    },
    template: '<CompetitionRefereeDesk v-bind="args" />',
  }),
}
