<template>
  <div class="waiting-overlay">
    <div v-if="mobile && $slots.tools" class="waiting-tools"><slot name="tools" /></div>
    <div class="waiting-panel">
      <section class="waiting-main">
        <slot name="main" />
      </section>
      <aside class="waiting-side" aria-label="房間成員與操作">
        <slot name="side" />
        <slot v-if="!mobile" name="tools" />
      </aside>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useMediaQuery } from '@vueuse/core'

const mobile = useMediaQuery('(max-width: 600px)')
</script>

<style scoped>
@reference "../assets/css/main.css";

.waiting-overlay { @apply absolute inset-0 flex items-start justify-center overflow-y-auto py-6; z-index: 13; background: linear-gradient(rgba(9,20,15,.28),rgba(9,20,15,.5)), #09140f url('/backgrounds/private-room.webp') center / cover; }
.waiting-panel { width: min(860px, calc(100% - 64px)); @apply my-auto grid grid-cols-[minmax(0,1.45fr)_minmax(240px,.75fr)] gap-6 border p-7 text-left; border-color: var(--ui-glass-stroke); border-radius: 28px; background: var(--ui-glass-fill); box-shadow: var(--ui-glass-shadow); backdrop-filter: blur(22px); -webkit-backdrop-filter: blur(22px); }
.waiting-main { @apply min-w-0; }
.waiting-side { @apply grid min-w-0 content-start gap-4 border-l border-[var(--app-border)] pl-6; }
.waiting-main :deep(h2) { @apply mt-0 font-serif text-3xl text-gold-light; }
.waiting-main :deep(p:not(.section-kicker)) { @apply text-sm text-muted; }
.waiting-side :slotted(.result-actions) { @apply mt-0; }

@media (max-width: 600px) {
  .waiting-tools { position: absolute; top: 10px; right: 16px; display: flex; gap: 8px; }
  .waiting-tools :slotted(button) {
    min-height: 44px;
    padding: 0 14px;
    border: 1px solid var(--ui-glass-stroke);
    border-radius: 24px;
    background: rgba(17,23,19,.88);
    color: #f1ecdc;
    font-size: 14px;
  }
  .waiting-overlay { padding: 60px 16px max(14px, env(safe-area-inset-bottom)); }
  .waiting-panel {
    --room-gap: clamp(8px, 3dvh - 11px, 14px);
    width: 100%;
    min-width: 0;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--room-gap);
    padding: clamp(12px, 2dvh, 18px) 14px;
    border-radius: 22px;
    overflow-wrap: anywhere;
  }
  .waiting-main :deep(h2) { font-size: 23px; line-height: 1.35; margin-bottom: 4px; }
  .waiting-main :deep(p:not(.section-kicker)) { font-size: 13px; }
  .waiting-main :deep(.waiting-section) { margin-top: var(--room-gap); }
  .waiting-side { border: 0; padding: 0; gap: var(--room-gap); }
}
</style>

<style>
/* 席位與操作由等待室擁有，正式頁面與整頁故事共用同一份樣式。 */
.waiting-overlay .waiting-members { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
.waiting-overlay .waiting-members > span { display: grid; gap: 8px; padding: 14px 12px; border: 1px solid var(--ui-glass-stroke); border-radius: 14px; background: color-mix(in srgb, var(--app-surface-muted) 72%, transparent); font-size: 13px; color: var(--app-text-muted); overflow-wrap: anywhere; }
.waiting-overlay .waiting-members > .joined { border-color: var(--app-accent); color: var(--app-text); }
.waiting-overlay .waiting-members small, .waiting-observers small { font-size: 11px; color: var(--app-text-muted); }
.waiting-overlay .waiting-members button, .waiting-observers > span button { min-height: 28px; border: 0; background: transparent; font-size: 11px; color: var(--app-danger); }
.waiting-observer-pages, .waiting-observers { display: grid; gap: 10px; }
.waiting-observer-pages h3 { margin: 0; font-size: 13px; }
.waiting-observers > span { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 10px; border: 1px solid var(--ui-glass-stroke); border-radius: 12px; background: var(--app-surface-muted); font-size: 12px; }
.waiting-observers > span button { margin-left: auto; }
.waiting-overlay .result-actions { display: flex; flex-direction: column-reverse; gap: 12px; margin: 0; }
@media (max-width: 600px) {
  .waiting-overlay .waiting-members { gap: 8px; }
  .waiting-overlay .waiting-members > span {
    grid-template-columns: minmax(0, 1fr) auto;
    align-content: center;
    gap: 3px;
    min-height: clamp(60px, 9dvh, 76px);
    padding: 7px 9px;
    font-size: 14px;
  }
  .waiting-members .seat-name { font-weight: 600; line-height: 1.3; }
  .waiting-overlay .waiting-members > span:has(button) { padding-right: 5px; }
  .waiting-overlay .waiting-members small { grid-column: 1; font-size: 12px; }
  .waiting-overlay .waiting-members button { grid-area: 1 / 2 / 3 / 3; align-self: center; }
  .waiting-overlay .waiting-members button, .waiting-observers > span button { min-width: 44px; min-height: 44px; font-size: 12px; }
  .waiting-observers > span { min-height: 48px; padding: 4px 8px; font-size: 14px; flex-wrap: nowrap; }
  .waiting-observers > span > span { overflow-wrap: anywhere; }
  .waiting-observers > span > :is(small, button) { flex: none; }
  .waiting-overlay .result-actions { flex-direction: row; gap: 10px; }
  .waiting-overlay .result-actions button { min-height: 46px; }
  .waiting-overlay .result-actions .ghost-button { min-width: 28%; font-size: 14px; }
  .waiting-overlay .result-actions > :is(.primary-button, :only-child) { flex: 1; }
}
</style>
