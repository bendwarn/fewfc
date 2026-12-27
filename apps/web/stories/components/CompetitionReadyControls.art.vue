<script setup lang="ts">
import CompetitionReadyControls from '../../app/components/CompetitionReadyControls.vue'

defineArt(CompetitionReadyControls)

type Props = InstanceType<typeof CompetitionReadyControls>['$props']

const base = {
  submitReady: async (ready: boolean) => ({ ready }),
  gameId: 'game-demo',
  mode: { kind: 'ordinary' },
  sessionUserId: null,
  roomStatus: 'Waiting',
  memberUserId: null,
  memberReady: false,
  memberConnected: false,
  socketConnected: false,
  loading: false,
} satisfies Props
const invalidCompetitionContextProps = { ...base, mode: { kind: 'invalid' } } satisfies Props
</script>

<art title="準備控制" category="競賽">
  <variant name="ordinary-game" default>
    <CompetitionReadyControls v-bind="base" />
  </variant>
  <variant name="invalid-competition-context">
    <CompetitionReadyControls v-bind="invalidCompetitionContextProps" />
  </variant>
</art>
