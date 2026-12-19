<template>
  <Teleport to="body">
    <div
      v-if="open"
      ref="shell"
      class="modal-shell"
      :class="[rootClass, { 'modal-shell--minimized': minimized }]"
      :style="rootStyle"
      @click.self="!minimized && requestClose()"
    >
      <button
        v-if="!minimized && !closeDisabled"
        class="modal-shell-backdrop"
        type="button"
        tabindex="-1"
        aria-label="關閉視窗"
        @click="requestClose"
      />
      <div v-else-if="!minimized" class="modal-shell-backdrop" aria-hidden="true" />
      <section
        ref="panel"
        class="modal-shell-panel"
        :class="[panelClass, { 'modal-shell-panel--minimizable': minimizable }]"
        role="dialog"
        aria-modal="true"
        :aria-labelledby="labelledby"
        :aria-describedby="describedby"
        :aria-label="ariaLabel"
        tabindex="-1"
        @keydown="handleKeydown"
      >
        <slot name="summary" />
        <template v-if="minimizable">
          <div class="modal-shell-toolbar">
            <button
              ref="sizeToggle"
              class="modal-shell-size-toggle"
              type="button"
              :aria-expanded="!minimized"
              :aria-controls="contentId"
              @click="toggleMinimized"
            >
              {{ minimized ? '展開選擇' : '縮小查看戰場' }}
            </button>
          </div>
          <div
            v-show="!minimized"
            :id="contentId"
            class="modal-shell-content"
            @focusin="rememberContentFocus"
          >
            <slot />
          </div>
        </template>
        <slot v-else />
      </section>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { watch, onBeforeUnmount, nextTick, ref, useId, type StyleValue } from 'vue'
const props = withDefaults(defineProps<{
  open: boolean
  labelledby?: string
  describedby?: string
  ariaLabel?: string
  rootClass?: string
  rootStyle?: StyleValue
  panelClass?: string
  initialFocusSelector?: string
  closeDisabled?: boolean
  minimizable?: boolean
}>(), {
  labelledby: undefined,
  describedby: undefined,
  ariaLabel: undefined,
  rootClass: undefined,
  rootStyle: undefined,
  panelClass: undefined,
  initialFocusSelector: undefined,
  closeDisabled: false,
  minimizable: false,
})

const emit = defineEmits<{ close: [] }>()
const shell = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const sizeToggle = ref<HTMLButtonElement | null>(null)
const minimized = ref(false)
const contentId = useId()
let lastContentFocus: HTMLElement | null = null
let returnFocusTarget: HTMLElement | null = null
const inertSiblings = new Map<HTMLElement, { inert: boolean, ariaHidden: string | null }>()

function focusableElements() {
  if (minimized.value) return sizeToggle.value ? [sizeToggle.value] : []
  return Array.from(panel.value?.querySelectorAll<HTMLElement>(
    'summary, button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
  ) ?? []).filter(element => element.localName === 'summary' || !element.closest('details:not([open])'))
}

function focusInitialControl() {
  const target = props.initialFocusSelector
    ? panel.value?.querySelector<HTMLElement>(props.initialFocusSelector)
    : undefined
  const firstContentControl = focusableElements().find(element => element !== sizeToggle.value)
  const control = target ?? firstContentControl ?? sizeToggle.value ?? panel.value
  control?.focus()
}

function rememberContentFocus(event: FocusEvent) {
  if (event.target instanceof HTMLElement) lastContentFocus = event.target
}

async function toggleMinimized() {
  minimized.value = !minimized.value
  await nextTick()
  if (minimized.value) {
    sizeToggle.value?.focus({ preventScroll: true })
    return
  }
  if (lastContentFocus?.getClientRects().length && !lastContentFocus.matches(':disabled')) {
    lastContentFocus.focus({ preventScroll: true })
    return
  }
  focusInitialControl()
}

function setBackgroundInert(inert: boolean) {
  if (inert) {
    inertSiblings.clear()
    let current = shell.value
    while (current?.parentElement) {
      const container = current.parentElement
      for (const child of Array.from(container.children)) {
        if (!(child instanceof HTMLElement) || child === current || inertSiblings.has(child)) continue
        inertSiblings.set(child, { inert: child.inert, ariaHidden: child.getAttribute('aria-hidden') })
        child.inert = true
        child.setAttribute('aria-hidden', 'true')
      }
      if (container === document.body) break
      current = container
    }
    return
  }
  for (const [child, previous] of inertSiblings) {
    child.inert = previous.inert
    if (previous.ariaHidden === null) child.removeAttribute('aria-hidden')
    else child.setAttribute('aria-hidden', previous.ariaHidden)
  }
  inertSiblings.clear()
}

function requestClose() {
  if (!props.closeDisabled) emit('close')
}

function handleEscape() {
  if (props.minimizable && (minimized.value || props.closeDisabled)) void toggleMinimized()
  else requestClose()
}

function handleKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    handleEscape()
    return
  }
  if (event.key !== 'Tab') return
  const focusable = focusableElements()
  if (!focusable.length) return
  const first = focusable[0]!
  const last = focusable.at(-1)!
  if (event.shiftKey && (document.activeElement === first || document.activeElement?.matches('[tabindex="-1"]'))) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault()
    first.focus()
  }
}

function handleWindowKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || !props.open) return
  event.preventDefault()
  handleEscape()
}

watch(() => props.open, async (open) => {
  if (typeof window === 'undefined') return

  if (open) {
    returnFocusTarget = document.activeElement instanceof HTMLElement ? document.activeElement : null
    await nextTick()
    // 在父元件以 v-if 建立本元件時，第一次 nextTick 可能仍早於 root ref。
    if (!shell.value) await nextTick()
    setBackgroundInert(true)
    focusInitialControl()
    window.addEventListener('keydown', handleWindowKeydown)
  } else {
    window.removeEventListener('keydown', handleWindowKeydown)
    setBackgroundInert(false)
    minimized.value = false
    lastContentFocus = null
    void nextTick(() => returnFocusTarget?.focus())
  }
}, { immediate: true })

onBeforeUnmount(() => {
  if (typeof window === 'undefined') return

  window.removeEventListener('keydown', handleWindowKeydown)
  setBackgroundInert(false)
  if (props.open) void nextTick(() => returnFocusTarget?.focus())
})
</script>

<style scoped>
.modal-shell {
  position: fixed;
  z-index: 70;
  inset: 0;
  display: grid;
  place-items: center;
  overflow-y: auto;
  padding: 20px;
}
.modal-shell-backdrop {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  border: 0;
  padding: 0;
  cursor: default;
  background: var(--app-overlay);
  backdrop-filter: blur(3px);
}
.modal-shell-panel {
  position: relative;
  z-index: 1;
  max-height: calc(100dvh - 40px);
  max-width: 100%;
  overflow-y: auto;
}
.modal-shell-panel--minimizable {
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.modal-shell-content {
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}
.modal-shell-toolbar {
  display: flex;
  flex: none;
  justify-content: flex-end;
}
.modal-shell-size-toggle {
  min-height: 44px;
  border: 1px solid var(--app-border-strong);
  border-radius: 10px;
  padding: 0 12px;
  background: var(--app-surface-raised);
  color: var(--app-text);
  font-size: 12px;
  font-weight: 600;
}
.modal-shell-size-toggle:hover {
  border-color: var(--app-accent);
}
.modal-shell-size-toggle:focus-visible {
  outline: 2px solid var(--app-accent);
  outline-offset: 2px;
}
</style>
