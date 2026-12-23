<template>
  <div
    class="discard-pile-control"
    role="group"
    :aria-label="owner ? `${ownerLabel || '玩家'}的牌堆` : '共用牌堆'"
    :class="[
      { disabled: unavailable, compact, shared: !owner },
      position ? `discard-position-${position}` : '',
    ]"
  >
    <span v-if="!compact" class="discard-pile-label">{{ scopeLabel }}</span>
    <button
      class="discard-pile-trigger"
      type="button"
      aria-haspopup="dialog"
      aria-controls="discard-composition"
      :aria-expanded="open"
      :aria-disabled="unavailable"
      :disabled="unavailable && !featuredCard"
      :aria-label="detailLabel"
      @click.stop="requestToggle"
    >
      <GameCard
        v-if="featuredCard"
        class="featured-discard-card"
        :card="featuredCard"
        :selectable="false"
      />
      <span v-else-if="compact" class="discard-deck-count" aria-hidden="true">
        <span>庫</span>
        <span>{{ deckCount }}</span>
      </span>
      <span v-else class="discard-counts" aria-hidden="true">
        <span>{{ count }}</span>
        <span class="discard-count-divider">—</span>
        <span>{{ deckCount }}</span>
      </span>
      <span v-if="compact" class="discard-ribbon" aria-hidden="true">
        棄牌 <b :class="{ 'three-digits': count >= 100 }">{{ count }}</b>
      </span>
    </button>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import GameCard from '~/components/GameCard.vue'
import type { PublicCard } from '~/types/fewfc'

const props = withDefaults(defineProps<{
  owner: string | null
  ownerLabel?: string
  count: number
  deckCount?: number
  featuredCard?: PublicCard | null
  unavailable: boolean
  open: boolean
  compact?: boolean
  position?: 'top' | 'left' | 'right' | 'bottom' | null
}>(), {
  ownerLabel: '',
  deckCount: 0,
  featuredCard: null,
  compact: false,
  position: null,
})

const emit = defineEmits<{
  toggle: [trigger: HTMLButtonElement]
}>()

const scopeLabel = computed(() => {
  if (props.ownerLabel) return `${props.ownerLabel}的棄牌`
  if (props.owner) return '玩家的棄牌'
  return '共用棄牌'
})

const detailLabel = computed(() => {
  const parts = [`查看${scopeLabel.value}詳情。目前棄牌 ${props.count} 張，牌庫 ${props.deckCount} 張`]
  if (props.featuredCard) parts.push(`上回合棄牌：${props.featuredCard.label}`)
  return parts.join('。')
})

function requestToggle(event: MouseEvent) {
  if (props.unavailable) return
  emit('toggle', event.currentTarget as HTMLButtonElement)
}
</script>

<style scoped>
@reference "../assets/css/main.css";

.discard-pile-control { @apply grid justify-items-center gap-1.5 text-[9px] text-[var(--app-text-muted)]; }
.discard-pile-label { @apply text-center; }
.discard-pile-trigger { @apply grid w-[52px] place-items-center overflow-hidden font-serif text-xl text-[#d4b76d] p-0; aspect-ratio: 5 / 7; border: 1px solid color-mix(in srgb, var(--app-text) 29%, transparent); border-radius: 10px; background: linear-gradient(140deg, rgba(239,255,246,.17), rgba(122,174,143,.035) 54%, transparent 78%), color-mix(in srgb, var(--app-surface-raised) 72%, transparent); box-shadow: inset 0 1px rgba(255,255,255,.24), 0 8px 18px rgba(0,0,0,.18); -webkit-backdrop-filter: saturate(1.22) blur(14px); backdrop-filter: saturate(1.22) blur(14px); transition: border-color .16s ease; }
.discard-pile-trigger:hover[aria-disabled="false"] { border-color: color-mix(in srgb, var(--app-accent) 75%, white); }
.discard-pile-trigger:focus-visible { outline: 2px solid #d1ad62; outline-offset: 3px; }
.discard-pile-control.disabled .discard-pile-trigger { @apply cursor-not-allowed opacity-45; }
.discard-pile-trigger > .featured-discard-card { width: auto; max-width: calc(100% - 4px); height: calc(100% - 4px); box-shadow: none; }
.discard-counts { @apply grid w-full place-items-center py-1 leading-none; aspect-ratio: 5 / 7; }
.discard-count-divider { @apply text-sm text-[var(--app-text-muted)]; }
.discard-position-top .discard-pile-trigger { width: 32px; }

@media (min-width: 901px) {
  .discard-pile-control { font-size: 11px; }
}

@media (max-width: 600px) {
  .discard-pile-trigger { width: 38px; }
  .discard-position-top .discard-pile-trigger { width: 20px; }
  .shared .discard-pile-trigger { width: 30px; }
}

/* 點擊區保持方形，露出的底牌和飾帶都不參與排版。 */
.compact .discard-pile-trigger {
  position: relative;
  height: 44px;
  width: 44px;
  aspect-ratio: auto;
  border: 0;
  border-radius: 8px;
  box-shadow: none;
  background: transparent;
  -webkit-backdrop-filter: none;
  backdrop-filter: none;
}
.compact .discard-pile-trigger::before {
  content: '';
  position: absolute;
  left: 4px;
  top: 5px;
  width: 24px;
  height: 35px;
  transform: rotate(-11deg);
  border: 1px solid #c5b388;
  border-radius: 4px;
  background: #24433e;
  box-shadow: inset 0 0 0 2px #24433e, inset 0 0 0 3px #dfcf9c66;
}
.compact .discard-pile-trigger:focus-visible { outline-color: var(--app-accent-strong); outline-offset: -2px; }
.compact.disabled .discard-pile-trigger { opacity: 1; }
.compact.disabled .discard-ribbon { background: #35413e; border-color: #abb5ae; }
.compact.disabled .discard-ribbon b { color: inherit; }
.compact.disabled .discard-pile-trigger::before { opacity: .45; }
.compact .discard-pile-trigger:is(:hover, [aria-expanded="true"])[aria-disabled="false"]::before {
  background: var(--app-accent);
  border-color: var(--app-accent-strong);
}
.compact .discard-pile-trigger :deep(.featured-discard-card),
.discard-deck-count {
  position: relative;
  width: 26px;
  height: 40px;
  border-radius: 4px;
  box-shadow: 0 1px 3px #0006;
}
.discard-deck-count {
  display: grid;
  align-content: start;
  background: var(--app-surface-subtle);
  color: var(--app-text);
  font: 600 12px/12px var(--font-sans);
}
.discard-ribbon {
  position: absolute;
  bottom: 0;
  inset-inline: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 2px;
  border-block: 1px solid #d9bd80;
  border-radius: 3px;
  background: linear-gradient(90deg, #21382f, #10211df2 50%, #21382f);
  color: #fff8e4;
  font: 600 12px/16px var(--font-sans);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  pointer-events: none;
}
.discard-ribbon b { color: #ffda89; font-weight: 800; }
.discard-ribbon .three-digits { font-size: 10px; }
/* 桌面下排沿用飾帶，保留較大的棄牌預覽與點擊範圍。 */
@media (min-width: 601px) {
  .compact.discard-position-bottom .discard-pile-trigger { width: 60px; height: 76px; }
  .compact.discard-position-bottom .discard-pile-trigger::before { width: 40px; height: 60px; }
  .compact.discard-position-bottom .discard-pile-trigger :deep(.featured-discard-card),
  .compact.discard-position-bottom .discard-deck-count { width: 46px; height: 69px; }
  .compact.discard-position-bottom .discard-deck-count { padding-top: 5px; font-size: 15px; line-height: 20px; }
}
</style>
