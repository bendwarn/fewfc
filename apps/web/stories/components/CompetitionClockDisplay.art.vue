<script setup lang="ts">
import CompetitionClockDisplay from '../../app/components/CompetitionClockDisplay.vue'

defineArt(CompetitionClockDisplay)

type Props = InstanceType<typeof CompetitionClockDisplay>['$props']

const base = {
  readClock: async () => { throw new Error('此情境不應查詢時計') },
  mode: { kind: 'ordinary' },
  gameId: 'game-demo',
  roomGameId: null,
  sessionUserId: null,
  memberUserId: null,
} satisfies Props
const signInRequiredProps = { ...base, mode: { kind: 'competition', context: { competitionId: 'cup-demo', matchId: 'match-demo', gameNumber: 1 } }, roomGameId: 'game-demo' } satisfies Props
</script>

<art title="對局時計" category="競賽">
  <variant name="ordinary-game" default>
    <CompetitionClockDisplay v-bind="base" />
  </variant>
  <variant name="sign-in-required">
    <CompetitionClockDisplay v-bind="signInRequiredProps" />
  </variant>
</art>
