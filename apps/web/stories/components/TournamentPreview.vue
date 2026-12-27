<script setup lang="ts">
import PlayerShell from '~/components/PlayerShell.vue'
import CompetitionTournamentView from '~/components/CompetitionTournamentView.vue'
import { tournamentCompletionPreview, type TournamentCompletionScenario } from '../fixtures/tournament-preview'
import { registerEndpoint } from '../mocks/runtime'
import { useColorTheme } from '../mocks/useColorTheme'

const { scenario, dark } = defineProps<{ scenario: TournamentCompletionScenario, dark?: boolean }>()
useColorTheme().setPreference(dark ? 'dark' : 'light')
registerEndpoint('/api/competitions/competition-a/tournament', () => tournamentCompletionPreview(scenario))
</script>

<template>
  <PlayerShell display-name="小明" connection-state="connected" :notifications="[]">
    <main style="max-width: 76rem; margin: 0 auto; padding: 1rem">
      <CompetitionTournamentView competition-id="competition-a" session-identity="player-story"
        :context-revision="1" :context-ready="true" />
    </main>
  </PlayerShell>
</template>
