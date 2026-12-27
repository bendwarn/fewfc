<script setup lang="ts">
import CompetitionTournamentManagement from '../../app/components/CompetitionTournamentManagement.vue'

defineArt(CompetitionTournamentManagement)

const base = {
  competitionId: 'cup-demo',
  sessionUserId: null,
  registration: null,
  contextReady: false,
  busy: false,
} satisfies InstanceType<typeof CompetitionTournamentManagement>['$props']
</script>

<art title="賽程設定" category="競賽">
  <variant name="context-loading" default>
    <CompetitionTournamentManagement v-bind="base" />
  </variant>
</art>
