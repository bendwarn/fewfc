import { useEventListener } from '@vueuse/core'
import type { PlayerNotification } from '#shared/game-room'
import { isTransientPlayerNotification } from '../lib/player-notifications'

export type BrowserNotificationState = NotificationPermission | 'unsupported' | 'unavailable'

export function useBrowserNotifications(openRoom: (gameId: string) => void) {
  const permission = ref<BrowserNotificationState>('unsupported')
  const active = new Map<string, () => void>()

  function refreshPermission() {
    permission.value = window.isSecureContext && typeof window.Notification === 'function'
      ? window.Notification.permission : 'unsupported'
  }

  async function requestPermission() {
    refreshPermission()
    if (permission.value !== 'default') return
    try {
      permission.value = await window.Notification.requestPermission()
    } catch {
      permission.value = 'unavailable'
    }
  }

  function close(id: string) {
    active.get(id)?.()
    active.delete(id)
  }

  function closeAll() {
    for (const id of active.keys()) close(id)
  }

  async function show(userId: string, item: PlayerNotification) {
    refreshPermission()
    if (permission.value !== 'granted') return
    const title = '五行戰鬥牌'
    const options = {
      body: item.message,
      icon: '/apple-touch-icon.png',
      tag: `fewfc:${userId}:${item.gameId}`,
    }
    const gameId = isTransientPlayerNotification(item) ? undefined : item.gameId
    try {
      const notice = new window.Notification(title, options)
      active.set(item.id, () => notice.close())
      notice.onclose = () => active.delete(item.id)
      notice.onclick = (event) => {
        event.preventDefault()
        if (!active.has(item.id)) return
        close(item.id)
        window.focus()
        if (gameId) openRoom(gameId)
      }
    } catch {
      // 部分行動瀏覽器只允許由 Service Worker 顯示通知。
      try {
        let cancelled = false
        active.set(item.id, () => { cancelled = true })
        await navigator.serviceWorker.register('/notification-worker.js')
        const registration = await navigator.serviceWorker.ready
        if (cancelled) return
        await registration.showNotification(title, { ...options, data: { id: item.id, gameId } })
        const hide = () => {
          void registration.getNotifications({ tag: options.tag }).then(notices => {
            for (const notice of notices) {
              if (notice.data?.id === item.id) notice.close()
            }
          }).catch(() => {})
        }
        if (cancelled) hide()
        else active.set(item.id, hide)
      } catch {
        active.delete(item.id)
        permission.value = 'unavailable'
      }
    }
  }

  onMounted(refreshPermission)
  useEventListener('focus', refreshPermission)
  onBeforeUnmount(closeAll)
  return { permission, requestPermission, show, close, closeAll }
}
