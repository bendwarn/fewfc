<script setup lang="ts">
import CompetitionRulingCorrection from '../../app/components/CompetitionRulingCorrection.vue'

defineArt(CompetitionRulingCorrection)

const base = {
  competitionId: 'cup-demo',
  sessionUserId: null,
  contextReady: false,
  matchId: '',
} satisfies InstanceType<typeof CompetitionRulingCorrection>['$props']
</script>

<art title="裁判更正" category="競賽">
  <variant name="context-loading" default>
    <CompetitionRulingCorrection v-bind="base" />
  </variant>
</art>
