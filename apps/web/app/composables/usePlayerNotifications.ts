import { useEventListener } from '@vueuse/core'
import { useBrowserNotifications } from './useBrowserNotifications'
import type {
  PlayerNotification,
  PlayerNotificationSocketMessage,
} from '#shared/game-room'
import {
  isTransientPlayerNotification,
  mergePlayerNotification,
  normalizePlayerNotifications,
  normalizeHandledPlayerNotificationIds,
  PLAYER_NOTIFICATION_TTL_MS,
  playerNotificationHandledIdStorageKey,
  playerNotificationStorageKey,
  restoreHandledPlayerNotificationIds,
  restorePlayerNotifications,
  serializeHandledPlayerNotificationIds,
  serializePlayerNotifications,
} from '../lib/player-notifications'

import type { LobbyOperations } from '#shared/realtime'

const notificationVisibleDurationMs = 5000

export function usePlayerNotifications(openRoom: (gameId: string) => void = () => {}) {
  const notifications = ref<PlayerNotification[]>([])
  const visibleNotifications = ref<PlayerNotification[]>([])
  const battlefieldGameId = ref('')
  const roomExit = shallowRef<PlayerNotification>()
  const browser = useBrowserNotifications(openRoom)
  const roomListRevision = ref(0)
  const channel = useRealtimeSocket<LobbyOperations>((value) => {
    const message = value as PlayerNotificationSocketMessage
    if (message.type === 'roomsChanged') roomListRevision.value += 1
    else if (message.type === 'notification') receiveNotification(message.data)
  })
  const connectionState = channel.connectionState
  let retentionExpiryTimer: ReturnType<typeof setTimeout> | undefined
  const notificationTimers = new Map<string, ReturnType<typeof setTimeout>>()
  const handledNotificationIds = new Set<string>()
  let activeUserId = ''
  let storageUsable = true
  let publishedBattlefield = ''

  function foregroundKey() {
    return `fewfc.foreground-battlefield:${activeUserId}`
  }

  function isForeground() {
    return document.visibilityState === 'visible' && document.hasFocus()
  }

  function releaseBattlefield() {
    if (!publishedBattlefield) return
    try {
      if (window.localStorage.getItem(foregroundKey()) === publishedBattlefield) {
        window.localStorage.removeItem(foregroundKey())
      }
    } catch {
      // 禁用儲存空間時只判斷本分頁。
    }
    publishedBattlefield = ''
  }

  function updateBattlefield() {
    releaseBattlefield()
    if (!import.meta.client || !activeUserId || !isForeground()) return
    const gameId = battlefieldGameId.value
    try {
      // 同帳號的其他分頁也會收到相同事件，只有前景分頁能決定要略過哪一房。
      if (gameId) window.localStorage.setItem(foregroundKey(), gameId)
      else window.localStorage.removeItem(foregroundKey())
      publishedBattlefield = gameId
    } catch {
      // 儲存失敗時仍可在本分頁消除通知。
    }
    if (gameId && notifications.value.some(item => item.gameId === gameId)) dismissRoom(gameId)
  }

  function viewingBattlefield(gameId: string) {
    if (isForeground()) return battlefieldGameId.value === gameId
    try {
      return window.localStorage.getItem(foregroundKey()) === gameId
    } catch {
      return false
    }
  }

  function replaceHandledNotificationIds(ids: readonly unknown[]) {
    handledNotificationIds.clear()
    for (const id of normalizeHandledPlayerNotificationIds(ids)) {
      handledNotificationIds.add(id)
    }
  }

  function persistHandledNotificationIds() {
    if (!import.meta.client || !activeUserId) return
    const key = playerNotificationHandledIdStorageKey(activeUserId)
    let stored: string[]
    try {
      stored = restoreHandledPlayerNotificationIds(window.localStorage.getItem(key))
    } catch {
      return
    }

    // 收據獨立於每房只保留一筆的通知清單，避免新訊息取代舊訊息後遺失去重 ID。
    const merged = normalizeHandledPlayerNotificationIds([
      ...stored,
      ...handledNotificationIds,
    ])
    replaceHandledNotificationIds(merged)
    try {
      window.localStorage.setItem(key, serializeHandledPlayerNotificationIds(merged))
    } catch {
      // 儲存空間不可用時，仍以目前頁面的記憶體收據防止一般重試重複顯示。
    }
  }

  function rememberHandledNotification(id: string) {
    if (!id || handledNotificationIds.has(id)) return
    replaceHandledNotificationIds([...handledNotificationIds, id])
    persistHandledNotificationIds()
  }

  function mergeStoredHandledNotificationIds() {
    if (!import.meta.client || !activeUserId) return
    try {
      replaceHandledNotificationIds([
        ...handledNotificationIds,
        ...restoreHandledPlayerNotificationIds(
          window.localStorage.getItem(playerNotificationHandledIdStorageKey(activeUserId)),
        ),
      ])
    } catch {
      // 收據讀取失敗不影響目前頁面的通知處理。
    }
  }

  function clearNotificationTimer(id: string) {
    const timer = notificationTimers.get(id)
    if (timer) clearTimeout(timer)
    notificationTimers.delete(id)
  }

  function hideNotification(id: string) {
    clearNotificationTimer(id)
    visibleNotifications.value = visibleNotifications.value.filter(notification => notification.id !== id)
  }

  function scheduleRetentionExpiry() {
    clearTimeout(retentionExpiryTimer)
    const expiry = notifications.value.reduce<number | undefined>((soonest, notification) => {
      const value = Date.parse(notification.createdAt) + PLAYER_NOTIFICATION_TTL_MS
      return soonest === undefined || value < soonest ? value : soonest
    }, undefined)
    if (expiry === undefined) return
    retentionExpiryTimer = setTimeout(() => {
      mutateRetainedNotifications(current => current)
    }, Math.max(0, expiry - Date.now()))
  }

  function replaceRetainedNotifications(next: readonly PlayerNotification[]) {
    const retained = normalizePlayerNotifications(next)
    const ids = new Set(retained.map(item => item.id))
    for (const item of notifications.value) {
      if (!ids.has(item.id)) clearPrompt(item.id)
    }
    notifications.value = retained
    scheduleRetentionExpiry()
  }

  function showNotification(notification: PlayerNotification) {
    const next = mergePlayerNotification(visibleNotifications.value, notification)
    if (next === visibleNotifications.value) return
    const replaced = visibleNotifications.value.find(item => item.gameId === notification.gameId)
    if (replaced) clearPrompt(replaced.id)
    visibleNotifications.value = next
    clearNotificationTimer(notification.id)
    notificationTimers.set(notification.id, setTimeout(() => hideNotification(notification.id), notificationVisibleDurationMs))
  }

  function mutateRetainedNotifications(
    mutation: (current: PlayerNotification[]) => PlayerNotification[],
  ) {
    const apply = (current: PlayerNotification[]) => {
      const next = mutation(current)
      replaceRetainedNotifications(next)
      return notifications.value
    }

    if (!import.meta.client || !activeUserId || !storageUsable) {
      return apply(notifications.value)
    }
    let current: PlayerNotification[]
    try {
      // 每次寫入先以目前儲存值為基礎，避免另一個分頁已消耗的通知復活。
      current = restorePlayerNotifications(
        window.localStorage.getItem(playerNotificationStorageKey(activeUserId)),
      )
    } catch {
      storageUsable = false
      return apply(notifications.value)
    }
    const next = mutation(current)
    try {
      window.localStorage.setItem(
        playerNotificationStorageKey(activeUserId),
        serializePlayerNotifications(next),
      )
      replaceRetainedNotifications(next)
      return next
    } catch {
      // 儲存空間不可用時，通知仍只在目前頁面可用。
      storageUsable = false
      return apply(notifications.value)
    }
  }

  function setUserId(userId: string) {
    if (activeUserId === userId) return
    releaseBattlefield()
    browser.closeAll()
    roomExit.value = undefined
    disconnect()
    activeUserId = userId
    storageUsable = true
    replaceHandledNotificationIds([])
    visibleNotifications.value.forEach(notification => clearNotificationTimer(notification.id))
    visibleNotifications.value = []
    notifications.value = []
    clearTimeout(retentionExpiryTimer)

    if (!import.meta.client || !userId) return
    try {
      replaceRetainedNotifications(restorePlayerNotifications(window.localStorage.getItem(playerNotificationStorageKey(userId))))
    } catch {
      // 讀取失敗不能阻止正常的房間連線。
    }
    try {
      replaceHandledNotificationIds(restoreHandledPlayerNotificationIds(
        window.localStorage.getItem(playerNotificationHandledIdStorageKey(userId)),
      ))
    } catch {
      // 收據讀取失敗不能阻止正常的房間連線。
    }
    updateBattlefield()
  }

  function receiveNotification(notification: PlayerNotification) {
    // 移出與解散必須讓各分頁各自離房，不受通知權限、焦點或跨分頁去重影響。
    if (isTransientPlayerNotification(notification)) roomExit.value = notification
    const userId = activeUserId
    const silent = viewingBattlefield(notification.gameId)
    const deliver = () => {
      if (!userId || activeUserId !== userId) return
      mergeStoredHandledNotificationIds()
      deliverNotification(notification, silent || viewingBattlefield(notification.gameId))
    }
    // 同一帳號的分頁依序檢查收據，避免同時送出多份瀏覽器通知。
    if (navigator.locks) {
      void navigator.locks.request(playerNotificationStorageKey(userId), deliver).catch(deliver)
    } else deliver()
  }

  function deliverNotification(notification: PlayerNotification, silent: boolean) {
    if (handledNotificationIds.has(notification.id)
      || notifications.value.some(current => current.id === notification.id)
      || visibleNotifications.value.some(current => current.id === notification.id)) return
    const transient = isTransientPlayerNotification(notification)
    if (silent || transient) {
      dismissRoom(notification.gameId)
    } else {
      mutateRetainedNotifications(current => mergePlayerNotification(current, notification))
    }
    rememberHandledNotification(notification.id)
    // 同房的普通更新若被補位通知擋下，也不可覆蓋瀏覽器中的補位提醒。
    if (silent || (!transient && !notifications.value.some(item => item.id === notification.id))) return
    showNotification(notification)
    void browser.show(activeUserId, notification)
  }

  function connect() {
    if (activeUserId) channel.connect('/api/notifications/socket')
  }

  function disconnect() {
    channel.close()
  }

  function dismiss(id: string) {
    hideNotification(id)
  }

  function clearPrompt(id: string) {
    hideNotification(id)
    browser.close(id)
  }

  function clearNotifications(ids: readonly string[]) {
    const selected = new Set(ids)
    for (const id of selected) clearPrompt(id)
    // 只清除玩家點選時看見的項目，保留其他分頁剛收到的同房新通知。
    mutateRetainedNotifications(current => current.filter(item => !selected.has(item.id)))
  }

  function dismissRoom(gameId: string) {
    mutateRetainedNotifications(current => current.filter(
      (notification) => notification.gameId !== gameId,
    ))
  }

  function handleStorage(event: StorageEvent) {
    if (!activeUserId) return
    const notificationKey = playerNotificationStorageKey(activeUserId)
    const handledIdKey = playerNotificationHandledIdStorageKey(activeUserId)
    if (event.key !== null && event.key !== notificationKey && event.key !== handledIdKey) return
    if (event.key === null || event.key === notificationKey) {
      try {
        // 事件的 newValue 可能已落後於目前儲存值，必須重新讀取才不會復活已消耗的房間。
        const stored = restorePlayerNotifications(window.localStorage.getItem(notificationKey))
        const latest = stored[0]
        const arrived = latest && !notifications.value.some(item => item.id === latest.id)
        replaceRetainedNotifications(stored)
        // 背景分頁可能先取得鎖。前景仍顯示站內提示，瀏覽器通知只由取得收據的分頁送出。
        if (arrived && isForeground() && !viewingBattlefield(latest.gameId)) showNotification(latest)
      } catch {
        replaceRetainedNotifications([])
      }
    }
    if (event.key === null || event.key === handledIdKey) mergeStoredHandledNotificationIds()
  }

  if (import.meta.client) {
    window.addEventListener('storage', handleStorage)
    useEventListener(['focus', 'pageshow'], updateBattlefield)
    useEventListener(['blur', 'pagehide'], releaseBattlefield)
    useEventListener(document, 'visibilitychange', updateBattlefield)
    watch(battlefieldGameId, updateBattlefield, { flush: 'sync' })
  }

  onBeforeUnmount(() => {
    setUserId('')
    clearTimeout(retentionExpiryTimer)
    notificationTimers.forEach(timer => clearTimeout(timer))
    notificationTimers.clear()
    if (import.meta.client) window.removeEventListener('storage', handleStorage)
  })

  return {
    notifications,
    battlefieldGameId,
    roomExit,
    browserPermission: browser.permission,
    requestBrowserPermission: browser.requestPermission,
    clearNotifications,
    request: channel.request,
    visibleNotifications,
    roomListRevision,
    connectionState,
    connect,
    disconnect,
    dismiss,
    dismissRoom,
    setUserId,
  }
}
