<template>
  <ModalShell :open="true" :describedby="summaryId" root-class="choice-overlay" panel-class="choice-overlay-panel" minimizable>
    <template #summary>
      <section class="sr-only" aria-label="戰況摘要" aria-live="polite" aria-atomic="true">
        <span :id="summaryId">需要你回應。{{ battleContext }}</span>
      </section>
    </template>
    <RoomOperationClock v-if="clock" :clock="clock" :player-label="playerLabel" />
    <slot />
  </ModalShell>
</template>

<script setup lang="ts">
import { useId } from 'vue'
import ModalShell from './ModalShell.vue'
import RoomOperationClock from './RoomOperationClock.vue'
import type { RoomClockSample } from '~/lib/room-clock'
import type { PlayerId } from '~/types/fewfc'

const summaryId = useId()
defineProps<{
  battleContext: string
  clock?: RoomClockSample
  playerLabel: (player: PlayerId) => string
}>()
</script>
