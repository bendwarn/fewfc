import { onScopeDispose, shallowRef } from 'vue'
import { useEventListener } from '@vueuse/core'

export function useHandPreview() {
  const preview = shallowRef<{ cardId: number, handTop: number } | null>(null)
  const handScrollLocked = shallowRef(false)
  let press: { pointerId: number, x: number, touch: Touch | null } | null = null
  let timer: ReturnType<typeof setTimeout> | undefined
  let suppressClick = false

  function cardAt(hand: HTMLElement, target: EventTarget | null) {
    const card = target instanceof Element ? target.closest<HTMLElement>('[data-card-id]') : null
    return card?.parentElement === hand ? card : null
  }

  function show(hand: HTMLElement, card: HTMLElement) {
    const cardId = Number(card.dataset.cardId)
    if (preview.value?.cardId !== cardId) {
      preview.value = { cardId, handTop: hand.getBoundingClientRect().top }
    }
  }

  function clear() {
    clearTimeout(timer)
    press = null
    handScrollLocked.value = false
    preview.value = null
  }

  function start(event: PointerEvent | KeyboardEvent) {
    const hand = event.currentTarget as HTMLElement
    const card = cardAt(hand, event.target)
    clear()
    suppressClick = false
    if (!card) return
    if ('pointerId' in event) press = { pointerId: event.pointerId, x: event.clientX, touch: null }
    timer = setTimeout(() => {
      if (card.parentElement !== hand) return
      suppressClick = true
      if (press?.touch) {
        // 慣性捲動中再次長按時，瀏覽器可能不允許取消 touchmove，改由牌列鎖住捲動。
        handScrollLocked.value = true
        move(hand, press.touch)
      } else show(hand, card)
    }, 480)
  }

  function move(hand: HTMLElement, point: PointerEvent | Touch) {
    if (!press) return
    if (!suppressClick) {
      if (Math.abs(point.clientX - press.x) < 8) return
      clearTimeout(timer)
      suppressClick = true
    }
    // 觸控事件會持續送到起始那張牌。依座標找目前的牌，經過牌縫時沿用上一張。
    const target = document.elementFromPoint(point.clientX, point.clientY)
    const card = cardAt(hand, target)
    if (card) show(hand, card)
    else if (!hand.contains(target)) preview.value = null
  }

  function endPointer(event: PointerEvent) {
    if (press?.pointerId === event.pointerId && !press.touch) clear()
  }

  const handEvents = {
    onPointerdown(event: PointerEvent) {
      if (event.isPrimary && event.button === 0) start(event)
    },
    onPointermove(event: PointerEvent) {
      if (press?.pointerId !== event.pointerId || press.touch) return
      if (event.pointerType === 'mouse' && !(event.buttons & 1)) return clear()
      move(event.currentTarget as HTMLElement, event)
    },
    onPointerup: endPointer,
    onPointercancel: endPointer,
    onPointerleave: endPointer,
    // 瀏覽器接手捲動時會發送 pointercancel，觸控改由 touchend 或 touchcancel 收尾。
    onTouchstart(event: TouchEvent) {
      if (event.touches.length > 1) clear()
      else if (press) press.touch = event.touches[0]!
    },
    onTouchmove(event: TouchEvent) {
      if (!press || event.touches.length !== 1) return
      const hand = event.currentTarget as HTMLElement
      press.touch = event.touches[0]!
      move(hand, press.touch)
      if (suppressClick && event.cancelable && (handScrollLocked.value || hand.scrollWidth <= hand.clientWidth)) {
        event.preventDefault()
      }
    },
    onScroll(event: Event) {
      if (press?.touch && suppressClick) move(event.currentTarget as HTMLElement, press.touch)
    },
    onTouchend: clear,
    onTouchcancel: clear,
    onClickCapture(event: MouseEvent) {
      if (suppressClick && event.detail) {
        event.preventDefault()
        event.stopPropagation()
      }
      suppressClick = false
      clear()
    },
    // Tab 只移動焦點。空白鍵短按沿用按鈕選牌，長按預覽後放開不選牌。
    onKeydown(event: KeyboardEvent) {
      if (event.key === ' ' && !event.repeat && !press) start(event)
    },
    onKeyup(event: KeyboardEvent) {
      if (event.key !== ' ' || press) return
      if (suppressClick) event.preventDefault()
      suppressClick = false
      clear()
    },
    onFocusout() { if (!press) clear() },
  }

  useEventListener('keydown', event => { if (event.key === 'Escape') clear() })
  useEventListener('blur', clear)
  useEventListener('resize', clear)
  onScopeDispose(clear)
  return { preview, handEvents, handScrollLocked }
}
