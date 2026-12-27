<script setup lang="ts">
import CompetitionRefereeDesk from '../../app/components/CompetitionRefereeDesk.vue'
import { registerEndpoint } from '../mocks/runtime'

defineArt(CompetitionRefereeDesk)

const base = { organizerId: 'owner', sessionUserId: 'owner', competitionId: 'cup', busy: false } satisfies InstanceType<typeof CompetitionRefereeDesk>['$props']

const teams = ['6a12f516-6de7-4c3e-a7a1-915374e771f7', '9e86af56-7b0d-455c-a17f-f07fe72ed613']
const game = { gameId: 'game', gameNumber: 2 }
const scope = { competitionId: 'cup', matchId: 'stage-online-g0-r1-m1' }
const actionWindow = { type: 'action', team: teams[0], turn: 1 }
let matchRevision = 3
let paused = false
const match = `/api/competitions/cup/matches/${scope.matchId}`
registerEndpoint('/api/competitions/cup/referees', () => ({ desk: {
  competitionId: 'cup', organizerId: 'owner', refereeIds: [], revision: 9, history: [],
  matches: [{ matchId: scope.matchId, ...game, teams, matchRevision, pauseConfirmed: paused }],
} }))
registerEndpoint(match + '/clock', () => ({
  ...scope, game, matchRevision, matchStatus: 'open',
  clock: { sampledAtMs: 10_000, awaitingAuthority: false, running: paused ? null : actionWindow,
    paused: paused ? actionWindow : null, teams: teams.map(team => ({
      team, mainTimeRemainingMs: 119_500, byoyomiTimeRemainingMs: 10_000, byoyomiActive: false,
    })) },
}))
registerEndpoint(match + '/clock-control', async event => {
  const { action, commandId } = await event.json<{ action: string; commandId: string }>()
  paused = action === 'pause'
  return { ...scope, matchRevision: ++matchRevision, commandId, idempotent: false, action, nextClockDeadlineMs: null }
})
registerEndpoint(match + '/forfeit', async event => {
  const { commandId, loserId } = await event.json<{ commandId: string; loserId: string }>()
  return { ...scope, matchRevision: ++matchRevision, commandId, idempotent: false,
    result: { type: 'forfeit', loserId, winnerId: teams.find(id => id !== loserId) } }
})
</script>

<art title="裁判席" category="競賽">
  <variant name="live" default>
    <CompetitionRefereeDesk v-bind="base" />
  </variant>
</art>
