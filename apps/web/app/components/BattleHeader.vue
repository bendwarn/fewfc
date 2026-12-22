<template>
  <div ref="header" class="battle-header-reveal" @keydown.esc="dismiss">
    <button
      ref="trigger"
      type="button"
      class="battle-menu-trigger"
      :aria-expanded="expanded"
      aria-label="更多功能"
      @click="expanded = !expanded"
    >
      <svg width="22" height="22" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
        <circle cx="4" cy="12" r="2" /><circle cx="12" cy="12" r="2" /><circle cx="20" cy="12" r="2" />
      </svg>
    </button>
    <header class="site-header"><slot /></header>
  </div>
</template>

<script setup lang="ts">
import { ref, watch } from 'vue'
import { useEventListener, useMediaQuery } from '@vueuse/core'

const header = ref<HTMLElement>()
const trigger = ref<HTMLButtonElement>()
const expanded = ref(false)
const portraitPhone = useMediaQuery('(max-width: 600px) and (orientation: portrait)')
watch(portraitPhone, () => { expanded.value = false })

function dismiss(event: KeyboardEvent) {
  if (!expanded.value) return
  event.stopPropagation()
  expanded.value = false
  trigger.value?.focus()
}
useEventListener(['pointerdown', 'focusin'], event => {
  if (expanded.value && event.target instanceof Node && !header.value?.contains(event.target)) expanded.value = false
}, { capture: true })
</script>

<style>
.battle-header-reveal { flex: none; }
.battle-menu-trigger { display: none; }

/* 手機戰場共用原有帳號、外觀與通知按鈕，展開時不移動牌桌。 */
@media (max-width: 600px) and (orientation: portrait) {
  .app-shell:has(> .game-page[data-in-game="true"]) > .battle-header-reveal {
    position: absolute;
    top: 5px;
    right: 7px;
    z-index: 48;
  }
  .app-shell:has(> .game-page[data-in-game="true"]) .battle-menu-trigger {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgba(12, 31, 28, .82);
    color: #fff8e4;
  }
  .battle-menu-trigger:focus-visible { outline: 2px solid #f5d785; }
  .battle-menu-trigger:has(+ .site-header .notification-trigger span)::after {
    content: '';
    position: absolute;
    top: 6px;
    right: 6px;
    width: 8px;
    height: 8px;
    background: #f5d785;
    border-radius: 50%;
  }
  .app-shell:has(> .game-page[data-in-game="true"]) .battle-header-reveal .site-header {
    position: absolute;
    top: 48px;
    right: 1px;
    width: max-content;
    border: 1px solid var(--app-border);
    border-radius: 18px;
    padding: 8px;
    background: var(--app-surface-raised);
  }
  .app-shell:has(> .game-page[data-in-game="true"]) .battle-menu-trigger[aria-expanded="false"] + .site-header,
  .app-shell:has(> .game-page[data-in-game="true"]) .site-header > button { display: none; }
  .battle-header-reveal .battle-menu-trigger[aria-expanded="true"] + .site-header :is(.notification-trigger,.theme-selector-trigger) { width: 44px; height: 44px; }
  .battle-header-reveal .battle-menu-trigger[aria-expanded="true"] + .site-header .theme-selector-menu { left: 0; right: auto; }
  .battle-menu-trigger[aria-expanded="true"] + .site-header :is(.profile-menu, .theme-selector-menu) button { min-height: 44px; }
  .battle-menu-trigger[aria-expanded="true"] + .site-header .notification-panel { max-height: calc(100dvh - 130px); }
}

/* 對局導覽浮於畫面上；頂端感應帶與鍵盤焦點皆可喚出，不佔戰場高度。 */
@media (min-width: 901px) {
  .app-shell:has(> .game-page[data-in-game="true"]) > .battle-header-reveal {
    position: fixed;
    inset: 0 0 auto;
    z-index: 45;
    height: 16px;
  }
  .app-shell:has(> .game-page[data-in-game="true"]) > .battle-header-reveal > .site-header {
    transform: translateY(calc(-100% - 12px));
    opacity: 0;
    pointer-events: none;
    transition: transform .2s ease, opacity .2s ease;
  }
  .app-shell:has(> .game-page[data-in-game="true"]) > .battle-header-reveal:is(:hover, :focus-within, :has([aria-expanded="true"])) > .site-header {
    transform: translateY(0);
    opacity: 1;
    pointer-events: auto;
  }
}

@media (prefers-reduced-motion: reduce) {
  .battle-header-reveal > .site-header { transition: none !important; }
}
</style>
