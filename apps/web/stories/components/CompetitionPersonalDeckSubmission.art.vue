<script setup lang="ts">
import CompetitionPersonalDeckSubmission from '../../app/components/CompetitionPersonalDeckSubmission.vue'

defineArt(CompetitionPersonalDeckSubmission)

const base = {
  currentUserId: null,
  activeTeam: null,
  lifecycle: 'draft',
  personalDecks: 'disabled',
  registrationDeadline: Date.UTC(2026, 10, 1),
  busy: false,
  pending: false,
  ownDeckSubmitted: false,
} satisfies InstanceType<typeof CompetitionPersonalDeckSubmission>['$props']
</script>

<art title="個人牌組提交" category="競賽">
  <variant name="no-active-team" default>
    <CompetitionPersonalDeckSubmission v-bind="base" />
  </variant>
</art>
