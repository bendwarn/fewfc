import { onScopeDispose, shallowRef, type VNode } from 'vue'

export function useBattleActionHint() {
  const actionDetail = shallowRef<{ anchor: HTMLButtonElement, text: string } | null>(null)
  let pressTimer: ReturnType<typeof setTimeout> | undefined
  let previewedButton: HTMLButtonElement | null = null

  function hideActionDetail() {
    clearTimeout(pressTimer)
    actionDetail.value = null
  }

  function actionHint(text: string) {
    if (!text) return {}

    function show(event: Event) {
      const anchor = event.currentTarget
      if (!(anchor instanceof HTMLButtonElement) || anchor.disabled) return
      clearTimeout(pressTimer)
      actionDetail.value = { anchor, text }
    }

    function leave(event: Event) {
      clearTimeout(pressTimer)
      if (actionDetail.value?.anchor === event.currentTarget) hideActionDetail()
    }

    return {
      'aria-description': text,
      onPointerenter(event: PointerEvent) {
        if (event.pointerType !== 'touch') show(event)
      },
      onPointerleave: leave,
      onFocus: show,
      onBlur: leave,
      onClickCapture(event: MouseEvent) {
        // 長按看說明後放開手指，不送出行動。鍵盤點擊與下一次輕點仍正常生效。
        if (event.detail && previewedButton === event.currentTarget) {
          event.preventDefault()
          event.stopImmediatePropagation()
        }
        previewedButton = null
        hideActionDetail()
      },
      onKeydown(event: KeyboardEvent) {
        if (event.key === 'Escape') hideActionDetail()
      },
      // 觸控沒有懸停，長按時保留原本的說明操作。
      onPointerdown(event: PointerEvent) {
        previewedButton = null
        const anchor = event.currentTarget
        if (event.pointerType !== 'touch' || !(anchor instanceof HTMLButtonElement)) return
        clearTimeout(pressTimer)
        pressTimer = setTimeout(() => {
          if (!anchor.isConnected || anchor.disabled) return
          previewedButton = anchor
          actionDetail.value = { anchor, text }
        }, 450)
      },
      onPointerup() { clearTimeout(pressTimer) },
      onPointercancel: hideActionDetail,
      // 選牌、換回合或關閉選單都可能直接卸載按鈕，不會觸發離開事件。
      onVnodeBeforeUnmount(node: VNode) {
        if (previewedButton === node.el) previewedButton = null
        if (actionDetail.value?.anchor === node.el) hideActionDetail()
      },
    }
  }

  onScopeDispose(hideActionDetail)
  return { actionDetail, actionHint, hideActionDetail }
}
