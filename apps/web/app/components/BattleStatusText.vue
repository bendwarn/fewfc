<template>
  <span ref="viewport" class="battle-status-text" :title="text">
    <span
      ref="content"
      :class="{ 'status-marquee': overflow > 0 }"
      :style="overflow > 0 ? { '--travel': -overflow + 'px', '--duration': Math.max(3, overflow / 24 + 2) + 's' } : undefined"
    ><slot>{{ text }}</slot></span>
  </span>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { useResizeObserver } from '@vueuse/core'

defineProps<{ text: string }>()
const viewport = ref<HTMLElement>()
const content = ref<HTMLElement>()
const overflow = ref(0)

// 字型載入、靈力變更與座位縮放都可能影響寬度。只移動超出的距離，讀屏只讀一次。
useResizeObserver([viewport, content], () => {
  if (viewport.value && content.value) {
    overflow.value = Math.max(0, content.value.offsetWidth - viewport.value.clientWidth)
  }
})
</script>

<style scoped>
.battle-status-text {
  display: block;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.battle-status-text > span { display: inline-block; width: max-content; vertical-align: top; }
.battle-status-text:has(.status-marquee) { text-align: start; }
@media (prefers-reduced-motion: no-preference) {
  .status-marquee { animation: reveal-status var(--duration) ease-in-out infinite alternate; }
}
@media (hover: hover) {
  .battle-status-text:hover .status-marquee { animation-play-state: paused; }
}
@keyframes reveal-status {
  0%, 18% { transform: translateX(0); }
  82%, 100% { transform: translateX(var(--travel)); }
}
@media (prefers-reduced-motion: reduce) {
  .battle-status-text { overflow-x: auto; scrollbar-width: none; }
}
</style>
