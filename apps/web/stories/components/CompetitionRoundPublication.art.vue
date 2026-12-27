<script setup lang="ts">
import CompetitionRoundPublication from '../../app/components/CompetitionRoundPublication.vue'

defineArt(CompetitionRoundPublication)

const base = {
  competitionId: 'cup-demo',
  sessionUserId: null,
  registration: null,
  contextReady: false,
} satisfies InstanceType<typeof CompetitionRoundPublication>['$props']
</script>

<art title="輪次公告" category="競賽">
  <variant name="context-loading" default>
    <CompetitionRoundPublication v-bind="base" />
  </variant>
</art>
