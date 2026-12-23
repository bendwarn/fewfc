import { mountSuspended } from '@nuxt/test-utils/runtime'
import { defineComponent, h } from 'vue'
import { afterEach, expect, it, vi } from 'vitest'
import type { PlayerNotification } from '#shared/game-room'
import { usePlayerNotifications } from '~/composables/usePlayerNotifications'
import {
  PLAYER_NOTIFICATION_TTL_MS,
  playerNotificationHandledIdStorageKey,
  playerNotificationStorageKey,
  restorePlayerNotifications,
  serializePlayerNotifications,
} from '~/lib/player-notifications'

class FakeWebSocket extends EventTarget {
  static CONNECTING = 0
  static OPEN = 1
  static CLOSING = 2
  readyState = FakeWebSocket.OPEN
  readonly url: string

  constructor(url: string) {
    super()
    this.url = url
  }

  close() {
    this.readyState = 3
    this.dispatchEvent(new Event('close'))
  }

  receive(notification: PlayerNotification) {
    this.dispatchEvent(new MessageEvent('message', {
      data: JSON.stringify({ type: 'notification', data: notification }),
    }))
  }
}

function notification(
  id: string,
  gameId: string,
  kind: PlayerNotification['kind'] = 'yourTurn',
): PlayerNotification {
  return {
    id,
    gameId,
    kind,
    message: `房間 ${gameId} 輪到你行動。`,
    createdAt: new Date().toISOString(),
  }
}

function installWebSocket(sockets: FakeWebSocket[]) {
  vi.stubGlobal('WebSocket', class extends FakeWebSocket {
    constructor(url: string) {
      super(url)
      sockets.push(this)
    }
  })
}

function installBrowserNotifications(permission: NotificationPermission = 'granted') {
  const shown: BrowserNotice[] = []
  class BrowserNotice {
    static permission = permission
    static requestPermission = vi.fn(async () => BrowserNotice.permission = 'granted')
    onclick?: (event: Event) => void
    close = vi.fn()
    constructor(readonly title: string, readonly options: NotificationOptions) {
      shown.push(this)
    }
  }
  vi.stubGlobal('isSecureContext', true)
  vi.stubGlobal('Notification', BrowserNotice)
  return { shown, BrowserNotice }
}

async function mountNotifications(openRoom?: (gameId: string) => void) {
  const component = defineComponent({
    setup() {
      return { playerNotifications: usePlayerNotifications(openRoom) }
    },
    render: () => h('div'),
  })
  const wrapper = await mountSuspended(component)
  return {
    wrapper,
    notifications: (wrapper.vm as unknown as {
      playerNotifications: ReturnType<typeof usePlayerNotifications>
    }).playerNotifications,
  }
}

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  window.localStorage.clear()
})

it('asks only on request, opens the correct room on click and never replays or routes a removal', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { shown, BrowserNotice } = installBrowserNotifications('default')
  const openRoom = vi.fn()
  const focus = vi.spyOn(window, 'focus').mockImplementation(() => {})
  const { wrapper, notifications } = await mountNotifications(openRoom)
  notifications.setUserId('player-a')
  notifications.connect()
  sockets[0]!.receive(notification('1', 'room-a'))
  expect(BrowserNotice.requestPermission).not.toHaveBeenCalled()
  expect(shown).toHaveLength(0)
  await notifications.requestBrowserPermission()
  expect(notifications.browserPermission.value).toBe('granted')
  expect(shown).toHaveLength(0)
  const next = notification('2', 'room-b')
  sockets[0]!.receive(next)
  sockets[0]!.receive(next)
  expect(shown).toHaveLength(1)
  expect(shown[0]!.options.body).toBe(next.message)
  shown[0]!.onclick?.(new Event('click'))
  expect(focus).toHaveBeenCalled()
  expect(openRoom).toHaveBeenCalledWith('room-b')
  expect(shown[0]!.close).toHaveBeenCalledOnce()
  sockets[0]!.receive(notification('3', 'room-a', 'removed'))
  shown[1]!.onclick?.(new Event('click'))
  expect(openRoom).toHaveBeenCalledOnce()
  expect(notifications.roomExit.value?.gameId).toBe('room-a')
  await wrapper.unmount()
})

it('silences only the focused battlefield, including its badge, and clears notices on returning to it', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { shown } = installBrowserNotifications()
  const focused = vi.spyOn(document, 'hasFocus').mockReturnValue(true)
  const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('visible')
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  notifications.battlefieldGameId.value = 'room-a'
  sockets[0]!.receive(notification('1', 'room-a'))
  expect(notifications.notifications.value).toEqual([])
  expect(notifications.visibleNotifications.value).toEqual([])
  expect(shown).toHaveLength(0)

  sockets[0]!.receive(notification('2', 'room-b'))
  focused.mockReturnValue(false)
  window.dispatchEvent(new Event('blur'))
  sockets[0]!.receive(notification('3', 'room-a'))
  expect(shown).toHaveLength(2)
  focused.mockReturnValue(true)
  window.dispatchEvent(new Event('focus'))
  expect(shown[1]!.close).toHaveBeenCalledOnce()
  expect(notifications.notifications.value.map(item => item.id)).toEqual(['2'])
  visibility.mockReturnValue('hidden')
  document.dispatchEvent(new Event('visibilitychange'))
  sockets[0]!.receive(notification('4', 'room-a'))
  expect(shown).toHaveLength(3)
  notifications.setUserId('player-b')
  expect(shown[2]!.close).toHaveBeenCalledOnce()
  await wrapper.unmount()
})

it('keeps in-app notices usable when browser notifications are blocked', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { shown, BrowserNotice } = installBrowserNotifications('denied')
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  await notifications.requestBrowserPermission()
  sockets[0]!.receive(notification('1', 'room-a'))
  expect(BrowserNotice.requestPermission).not.toHaveBeenCalled()
  expect(shown).toHaveLength(0)
  expect(notifications.notifications.value.map(item => item.id)).toEqual(['1'])
  expect(notifications.visibleNotifications.value.map(item => item.id)).toEqual(['1'])
  await wrapper.unmount()
})

it('keeps a seat promotion in all three views when a room update follows it', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { shown } = installBrowserNotifications()
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  sockets[0]!.receive(notification('1', 'room-a', 'seatPromoted'))
  sockets[0]!.receive(notification('2', 'room-a', 'roomChanged'))
  expect(notifications.notifications.value.map(item => item.id)).toEqual(['1'])
  expect(notifications.visibleNotifications.value.map(item => item.id)).toEqual(['1'])
  expect(shown).toHaveLength(1)
  expect(shown[0]!.close).not.toHaveBeenCalled()
  await wrapper.unmount()
})

it('uses a worker when direct notifications are unsupported and cancels delivery if cleared while registering', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  vi.stubGlobal('isSecureContext', true)
  vi.stubGlobal('Notification', class {
    static permission = 'granted'
    constructor() { throw new TypeError('Use showNotification') }
  })
  const showNotification = vi.fn()
  const close = vi.fn()
  const getNotifications = vi.fn(async () => [{ data: { id: '2' }, close }])
  const worker = { register: vi.fn(), ready: Promise.resolve({ showNotification, getNotifications }) }
  vi.stubGlobal('navigator', { serviceWorker: worker })
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  sockets[0]!.receive(notification('1', 'room-a'))
  notifications.clearNotifications(['1'])
  sockets[0]!.receive(notification('2', 'room-b'))
  await vi.waitFor(() => expect(showNotification).toHaveBeenCalledOnce())
  expect(showNotification).toHaveBeenCalledWith('五行戰鬥牌', expect.objectContaining({ data: { id: '2', gameId: 'room-b' } }))
  notifications.dismissRoom('room-b')
  await vi.waitFor(() => expect(close).toHaveBeenCalledOnce())
  await wrapper.unmount()
})

it('can clear one or all displayed IDs without clearing a later same-room replacement or reviving prompts', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { shown } = installBrowserNotifications()
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  sockets[0]!.receive(notification('1', 'room-a'))
  sockets[0]!.receive(notification('2', 'room-b'))
  sockets[0]!.receive(notification('3', 'room-c', 'dissolved'))
  notifications.clearNotifications(['1'])
  expect(shown[0]!.close).toHaveBeenCalledOnce()
  expect(notifications.visibleNotifications.value.map(item => item.id)).toEqual(['3', '2'])
  expect(notifications.notifications.value.map(item => item.id)).toEqual(['2'])

  const key = playerNotificationStorageKey('player-a')
  window.localStorage.setItem(key, serializePlayerNotifications([notification('4', 'room-b')]))
  notifications.clearNotifications(['2', '3'])
  expect(notifications.visibleNotifications.value).toEqual([])
  expect(restorePlayerNotifications(window.localStorage.getItem(key)).map(item => item.id)).toEqual(['4'])
  notifications.clearNotifications(['4'])
  sockets[0]!.receive(notification('1', 'room-a'))
  expect(notifications.notifications.value).toEqual([])
  expect(shown).toHaveLength(3)
  await wrapper.unmount()
})

it('keeps new room dots in memory when localStorage accepts reads but rejects writes', async () => {
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  const setItem = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new DOMException('quota exceeded', 'QuotaExceededError')
  })

  const socket = new FakeWebSocket('ws://example.test')
  vi.stubGlobal('WebSocket', class extends FakeWebSocket {
    constructor(url: string) {
      super(url)
      return socket
    }
  })
  notifications.connect()
  socket.receive(notification('1', 'room-a'))
  socket.receive(notification('2', 'room-b'))

  expect(notifications.notifications.value.map(item => item.gameId)).toEqual(['room-b', 'room-a'])
  setItem.mockRestore()
  await wrapper.unmount()
})

it('ignores a prior account socket after switching accounts', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  notifications.setUserId('player-b')
  notifications.connect()

  sockets[0]?.receive(notification('old', 'room-a'))
  sockets[1]?.receive(notification('new', 'room-b'))

  expect(notifications.notifications.value.map(item => item.gameId)).toEqual(['room-b'])
  expect(window.localStorage.getItem(playerNotificationStorageKey('player-a'))).toBeNull()
  await wrapper.unmount()
})

it('does not restore a consumed dot from a delayed storage event', async () => {
  const { wrapper, notifications } = await mountNotifications()
  const key = playerNotificationStorageKey('player-a')
  const oldValue = serializePlayerNotifications([notification('1', 'room-a')])
  window.localStorage.setItem(key, oldValue)
  notifications.setUserId('player-a')
  window.localStorage.removeItem(key)

  window.dispatchEvent(new StorageEvent('storage', { key, newValue: oldValue }))

  expect(notifications.notifications.value).toEqual([])
  await wrapper.unmount()
})

it('hides ordinary prompts after five seconds or dismissal without consuming their dots', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  vi.useFakeTimers()

  sockets[0]?.receive(notification('1', 'room-a'))
  expect(notifications.visibleNotifications.value.map(item => item.gameId)).toEqual(['room-a'])
  notifications.dismiss('1')
  expect(notifications.notifications.value.map(item => item.gameId)).toEqual(['room-a'])

  sockets[0]?.receive(notification('2', 'room-b'))
  await vi.advanceTimersByTimeAsync(5000)
  expect(notifications.visibleNotifications.value).toEqual([])
  expect(notifications.notifications.value.map(item => item.gameId)).toEqual(['room-b', 'room-a'])
  await wrapper.unmount()
})

it('does not replay a replaced room notification after a newer game notification', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()

  const roomChanged = notification('stable-room-change-id', 'room-a', 'roomChanged')
  const gameStarted = notification('game-started-id', 'room-a', 'gameStarted')
  sockets[0]?.receive(roomChanged)
  sockets[0]?.receive(gameStarted)
  sockets[0]?.receive(roomChanged)

  expect(notifications.visibleNotifications.value.map(item => item.kind)).toEqual(['gameStarted'])
  expect(notifications.notifications.value.map(item => item.kind)).toEqual(['gameStarted'])
  expect(window.localStorage.getItem(playerNotificationHandledIdStorageKey('player-a')))
    .toContain('stable-room-change-id')
  await wrapper.unmount()
})

it('restores handled IDs after remount even when a newer same-room notice replaced them', async () => {
  const firstSockets: FakeWebSocket[] = []
  installWebSocket(firstSockets)
  const first = await mountNotifications()
  first.notifications.setUserId('player-a')
  first.notifications.connect()
  const roomChanged = notification('stable-room-change-id', 'room-a', 'roomChanged')
  const gameStarted = notification('game-started-id', 'room-a', 'gameStarted')
  firstSockets[0]?.receive(roomChanged)
  firstSockets[0]?.receive(gameStarted)
  await first.wrapper.unmount()

  const secondSockets: FakeWebSocket[] = []
  installWebSocket(secondSockets)
  const second = await mountNotifications()
  second.notifications.setUserId('player-a')
  second.notifications.connect()
  secondSockets[0]?.receive(roomChanged)

  expect(second.notifications.visibleNotifications.value).toEqual([])
  expect(second.notifications.notifications.value.map(item => item.kind)).toEqual(['gameStarted'])
  await second.wrapper.unmount()
})

it('preserves an account storage entry through logout and restores only its dot', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  sockets[0]?.receive(notification('1', 'room-a'))
  notifications.dismiss('1')

  notifications.setUserId('')
  notifications.setUserId('player-b')
  expect(notifications.notifications.value).toEqual([])
  notifications.setUserId('player-a')

  expect(notifications.notifications.value.map(item => item.gameId)).toEqual(['room-a'])
  expect(notifications.visibleNotifications.value).toEqual([])
  expect(restorePlayerNotifications(window.localStorage.getItem(playerNotificationStorageKey('player-a')))).toHaveLength(1)
  await wrapper.unmount()
})

it('expires retained dots while the page remains open', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  vi.useFakeTimers({ now: Date.parse('2026-08-27T12:00:00.000Z') })
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  sockets[0]?.receive(notification('1', 'room-a'))

  await vi.advanceTimersByTimeAsync(PLAYER_NOTIFICATION_TTL_MS)
  expect(notifications.notifications.value).toEqual([])
  expect(restorePlayerNotifications(window.localStorage.getItem(playerNotificationStorageKey('player-a')))).toEqual([])
  await wrapper.unmount()
})

it('keeps removal and dissolution prompts transient while clearing older room dots', async () => {
  const sockets: FakeWebSocket[] = []
  installWebSocket(sockets)
  const { wrapper, notifications } = await mountNotifications()
  notifications.setUserId('player-a')
  notifications.connect()
  sockets[0]?.receive(notification('1', 'room-a'))
  sockets[0]?.receive(notification('2', 'room-a', 'removed'))
  sockets[0]?.receive(notification('3', 'room-b'))
  sockets[0]?.receive(notification('4', 'room-b', 'dissolved'))

  expect(notifications.notifications.value).toEqual([])
  expect(notifications.visibleNotifications.value.map(item => item.kind)).toEqual(['dissolved', 'removed'])
  expect(restorePlayerNotifications(window.localStorage.getItem(playerNotificationStorageKey('player-a')))).toEqual([])
  await wrapper.unmount()
})
