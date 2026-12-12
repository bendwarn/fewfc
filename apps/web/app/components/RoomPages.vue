<template>
  <div class="room-pages-heading">
    <slot name="heading" />
    <nav v-if="count > 1" :aria-label="label">
      <button type="button" :disabled="page === 1" aria-label="上一頁" @click="page--">←</button>
      <span aria-live="polite">{{ page }} / {{ count }}</span>
      <button type="button" :disabled="page === count" aria-label="下一頁" @click="page++">→</button>
    </nav>
  </div>
  <slot :items="visible" />
</template>

<script setup lang="ts" generic="T">
import { computed, ref, watch } from 'vue'
import { useMediaQuery } from '@vueuse/core'

const props = defineProps<{ items: readonly T[]; label: string; mobileSize: number }>()
const mobile = useMediaQuery('(max-width: 600px)')
const page = ref(1)
const size = computed(() => mobile.value ? props.mobileSize : Math.max(1, props.items.length))
const count = computed(() => Math.max(1, Math.ceil(props.items.length / size.value)))
watch(count, value => { page.value = Math.min(page.value, value) })
const visible = computed(() => props.items.slice((page.value - 1) * size.value, page.value * size.value))
</script>

<style scoped>
.room-pages-heading, nav { display: flex; align-items: center; justify-content: space-between; gap: 6px; }
nav { flex: none; font-size: 12px; font-variant-numeric: tabular-nums; }
nav button { width: 44px; height: 44px; border: 1px solid var(--ui-glass-stroke); border-radius: 12px; color: var(--app-accent-strong); font-size: 18px; }
nav button:disabled { opacity: .42; }
</style>
