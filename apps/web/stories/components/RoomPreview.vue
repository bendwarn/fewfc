<script setup lang="ts">
import { provide } from 'vue'
import { routeLocationKey, useRouter } from 'vue-router'
import PlayerShell from '~/components/PlayerShell.vue'
import RoomPage from '~/pages/rooms/[gameId].vue'
import { usePlayerNotifications } from '~/composables/usePlayerNotifications'
import { usePlayerSession } from '~/composables/usePlayerSession'
import { playerNotificationsKey } from '~/lib/player-notifications-context'
import { configureRoom } from '../mocks/room-runtime'
import { createRoomPageFixture, type RoomPageScenario } from '../fixtures/room-page'

const { scenario } = defineProps<{ scenario: RoomPageScenario }>()
const userId = scenario === 'guest-waiting' ? 'bob' : scenario === 'observer-waiting' ? 'watcher-0' : 'player-story'
const { response, offeredActions } = createRoomPageFixture(scenario)
const name = response.metadata.members.find(member => member.userId === userId)?.displayName ?? '小明'
usePlayerSession().setUser({ id: userId, name })
const location = useRouter().resolve('/rooms/story-room')
provide(routeLocationKey, { ...location, name: location.name ?? undefined })
provide(playerNotificationsKey, usePlayerNotifications())
configureRoom(response, offeredActions)
</script>

<template>
  <PlayerShell v-if="scenario.endsWith('-waiting') || scenario.startsWith('mobile-battle')"
    :display-name="name" connection-state="connected" :notifications="[]">
    <RoomPage />
  </PlayerShell>
  <div v-else style="display: flex; height: 100dvh"><RoomPage /></div>
</template>
