<script setup lang="ts">
import { provide } from 'vue'
import { routeLocationKey, useRouter } from 'vue-router'
import { useColorTheme } from '../mocks/useColorTheme'
import { setupPageFixture, type PageScenario } from '../fixtures/pages'
import PlayerShell from '~/components/PlayerShell.vue'
import AuthLayout from '~/layouts/auth.vue'
import LoginPage from '~/pages/login.vue'
import DeckPage from '~/pages/deck.vue'
import AccountPage from '~/pages/account.vue'
import ReplaysPage from '~/pages/replays/index.vue'
import ReplayPage from '~/pages/replays/[replayId].vue'
import CompetitionPage from '~/pages/competitions/index.vue'
import CompetitionDetail from '~/pages/competitions/[id].vue'
import PrivacyPage from '~/pages/privacy.vue'
import ErrorPage from '~/error.vue'

const screens = { login: LoginPage, deck: DeckPage, account: AccountPage, replays: ReplaysPage, replay: ReplayPage, competition: CompetitionPage, detail: CompetitionDetail, privacy: PrivacyPage, missing: ErrorPage }
const { page, scenario, dark } = defineProps<{ page: keyof typeof screens, scenario?: PageScenario, dark?: boolean }>()
const route = {
  login: '/login', deck: '/deck', account: '/account', privacy: '/privacy', missing: '/missing',
  replays: '/replays', replay: '/replays/replay-0', competition: '/competitions', detail: '/competitions/competition-a',
}[page]
const location = useRouter().resolve(route)
provide(routeLocationKey, { ...location, name: location.name ?? undefined })
setupPageFixture(scenario)
useColorTheme().setPreference(dark ? 'dark' : 'light')
</script>

<template>
  <AuthLayout v-if="page === 'login'"><LoginPage /></AuthLayout>
  <PrivacyPage v-else-if="page === 'privacy'" />
  <ErrorPage v-else-if="page === 'missing'" :error="{ statusCode: 404, message: '找不到頁面', name: 'Not Found', fatal: false, unhandled: false, toJSON: () => ({ statusCode: 404, message: '找不到頁面' }) }" />
  <PlayerShell v-else display-name="小明" connection-state="connected" :notifications="[]">
    <component :is="screens[page]" />
  </PlayerShell>
</template>
