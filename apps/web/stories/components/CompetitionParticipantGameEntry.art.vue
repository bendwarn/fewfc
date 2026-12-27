<script setup lang="ts">
import CompetitionParticipantGameEntry from '../../app/components/CompetitionParticipantGameEntry.vue'

defineArt(CompetitionParticipantGameEntry)

type Props = InstanceType<typeof CompetitionParticipantGameEntry>['$props']

const base = {
  competitionId: 'cup-demo',
  matchId: '',
  sessionUserId: null,
  participantTeamId: null,
  enabled: false,
  editable: false,
} satisfies Props
const organizerEntryProps = { ...base, editable: true } satisfies Props
</script>

<art title="參賽者對局入口" category="競賽">
  <variant name="sign-in-required" default>
    <CompetitionParticipantGameEntry v-bind="base" />
  </variant>
  <variant name="organizer-entry">
    <CompetitionParticipantGameEntry v-bind="organizerEntryProps" />
  </variant>
</art>
