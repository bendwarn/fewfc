<template>
  <template v-if="mobile">
    <button class="waiting-section" type="button" aria-haspopup="dialog" :aria-expanded="open" @click="open = true">
      <strong>{{ label }}</strong>
      <span>{{ summary }}</span>
    </button>
    <ModalShell v-if="open" :open="open" :aria-label="label" initial-focus-selector="summary, .waiting-observer-pages h3" panel-class="waiting-dialog" @close="open = false">
      <slot />
      <button class="primary-button" type="button" @click="open = false">完成</button>
    </ModalShell>
  </template>
  <slot v-else />
</template>

<script setup lang="ts">
import { useMediaQuery } from '@vueuse/core'
import { ref } from 'vue'
import ModalShell from './ModalShell.vue'

defineProps<{ label: string; summary: string }>()
const mobile = useMediaQuery('(max-width: 600px)')
const open = ref(false)
</script>

<style scoped>
.waiting-section {
  display: flex;
  align-items: center;
  gap: 12px;
  width: 100%;
  min-height: 48px;
  padding: 8px 14px;
  border: 1px solid var(--ui-glass-stroke);
  border-radius: 12px;
  background: color-mix(in srgb, var(--app-surface-muted) 68%, transparent);
  color: var(--app-text);
  font-size: 14px;
}
.waiting-section span { margin-left: auto; font-size: 13px; color: var(--app-accent-strong); }
.waiting-section::after { content: ''; width: 8px; height: 8px; border: solid currentColor; border-width: 1.5px 1.5px 0 0; transform: rotate(45deg); }
.waiting-section:focus-visible { outline: 2px solid var(--app-accent); outline-offset: 2px; }
:global(.waiting-dialog) {
  width: min(420px, 100%);
  padding: 16px;
  border: 1px solid var(--ui-glass-stroke);
  border-radius: 22px;
  background: var(--ui-popover-fill);
  box-shadow: var(--ui-glass-shadow);
  color: var(--app-text);
}
.primary-button { width: 100%; min-height: 44px; margin-top: 16px; }
</style>
