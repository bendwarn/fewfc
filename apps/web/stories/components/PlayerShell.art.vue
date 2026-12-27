<script setup lang="ts">
import type { PlayerNotification } from '#shared/game-room'
import PlayerShell from '../../app/components/PlayerShell.vue'
import LobbyScreen from '../../app/components/LobbyScreen.vue'
import DarkTheme from './DarkTheme.vue'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'
import { fn } from '@vitest/spy'

defineArt(PlayerShell)

type Props = InstanceType<typeof PlayerShell>['$props']

const turn: PlayerNotification = {
  id: 'turn-1', gameId: 'wood-duel', kind: 'yourTurn', message: '好友切磋：輪到你的回合。', createdAt: '2026-10-23T00:00:00Z',
}

const base = {
  displayName: '小明', connectionState: 'connected', browserPermission: 'default',
  notifications: [
    turn,
    { id: 'removed-1', gameId: 'old-room', kind: 'removed', message: '你已離開原來的房間。', createdAt: '2026-10-23T00:00:00Z' },
  ],
  retainedNotifications: [
    turn,
    { id: 'start-1', gameId: 'fire-duel', kind: 'gameStarted', message: '「五行擂臺」已開始。', createdAt: '2026-10-22T23:30:00Z' },
  ],
  onHome: fn(), onNavigate: fn(), onLogout: fn(), onOpenNotification: fn(), onDismiss: fn(),
  onClearNotifications: fn(), onRequestBrowserPermission: fn(),
} satisfies Props
const notificationListProps = { ...base, notifications: [], currentGameId: 'fire-duel' } satisfies Props
const clearNotificationsProps = { ...base, browserPermission: 'denied' } satisfies Props
const manyNotificationsProps = {
  ...base,
  notifications: [],
  retainedNotifications: Array.from({ length: 100 }, (_, index) => ({
    ...turn,
    id: `turn-${index}`,
    gameId: `room-${index}`,
    message: `「週末好友切磋第 ${100 - index} 桌」輪到你行動。`,
    createdAt: new Date(Date.parse(turn.createdAt) - index * 60_000).toISOString(),
  })),
} satisfies Props
const emptyNotificationsProps = { ...base, notifications: [], retainedNotifications: [], browserPermission: 'granted' } satisfies Props

const checkNotificationList = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  const trigger = canvas.getByRole('button', { name: '檢視通知，2 則' })
  await userEvent.click(trigger)
  const list = canvas.getByRole('region', { name: '房間通知' })
  expect(within(list).getAllByRole('listitem').length).toBe(2)
  expect(within(list).getByRole('button', { name: /五行擂臺.*目前房間/ }).matches(':disabled')).toBe(true)
  expect(list.querySelector('time')).toHaveAttribute('datetime', turn.createdAt)
  await userEvent.tab()
  expect(document.activeElement).toBe(within(list).getByRole('button', { name: '全部清除' }))
  await userEvent.tab()
  expect(document.activeElement).toBe(within(list).getByRole('button', { name: /好友切磋/ }))
  await userEvent.keyboard('{Escape}')
  expect(document.activeElement).toBe(trigger)
  expect(trigger).toHaveAttribute('aria-expanded', 'false')
  expect(notificationListProps.onDismiss.mock.calls.length).toBe(0)
  await userEvent.click(trigger)
  const enable = canvas.getByRole('button', { name: '開啟瀏覽器通知' })
  expect(notificationListProps.onRequestBrowserPermission.mock.calls.length).toBe(0)
  await userEvent.click(enable)
  expect(notificationListProps.onRequestBrowserPermission.mock.calls.length).toBe(1)
  await userEvent.tab()
  expect(document.activeElement).toBe(canvas.getByRole('button', { name: '小明的玩家選單' }))
  expect(trigger).toHaveAttribute('aria-expanded', 'false')
  await userEvent.click(trigger)
  await userEvent.click(canvas.getByRole('button', { name: /好友切磋.*進入房間/ }))
  expect(notificationListProps.onOpenNotification.mock.calls.at(-1)).toEqual([turn.gameId])
  expect(trigger).toHaveAttribute('aria-expanded', 'false')
})

const checkClearNotifications = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  await userEvent.click(canvas.getByRole('button', { name: '檢視通知，2 則' }))
  expect(canvas.getByText(/通知已遭封鎖/)).toBeVisible()
  const clear = canvas.getAllByRole('button', { name: '清除這則通知' })
  expect(canvas.getByRole('button', { name: '清除這則通知', description: turn.message })).toBe(clear[1])
  await userEvent.click(clear[1]!)
  expect(clearNotificationsProps.onClearNotifications.mock.calls.at(-1)).toEqual([[turn.id]])
  expect(document.activeElement).toBe(clear[2])
  await userEvent.click(canvas.getByRole('button', { name: '全部清除' }))
  expect(clearNotificationsProps.onClearNotifications.mock.calls.at(-1)).toEqual([['removed-1', turn.id, 'start-1']])
  expect(clearNotificationsProps.onOpenNotification.mock.calls.length).toBe(0)
})

const checkEmptyNotifications = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  const trigger = canvas.getByRole('button', { name: '檢視通知，0 則' })
  await userEvent.click(trigger)
  expect(canvas.getByText('目前沒有通知')).toBeVisible()
  await userEvent.click(canvas.getByRole('heading', { name: '大廳' }))
  expect(trigger).toHaveAttribute('aria-expanded', 'false')
})

const checkInteractions = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  const trigger = canvas.getByRole('button', { name: '小明的玩家選單' })
  await userEvent.click(trigger)
  await userEvent.click(canvas.getByRole('button', { name: '個人牌組' }))
  expect(base.onNavigate.mock.calls.at(-1)).toEqual(['/deck'])
  await userEvent.click(trigger)
  await userEvent.keyboard('{Escape}')
  expect(trigger).toHaveAttribute('aria-expanded', 'false')
  expect(document.activeElement).toBe(trigger)
  await userEvent.click(canvas.getByRole('button', { name: /好友切磋：輪到你的回合/ }))
  expect(base.onOpenNotification.mock.calls.at(-1)).toEqual(['wood-duel'])
  expect(canvas.getByRole('status')).toHaveTextContent(/你已離開原來的房間。/)
  await userEvent.click(canvas.getAllByRole('button', { name: '關閉通知' })[0]!)
  expect(base.onDismiss.mock.calls.at(-1)).toEqual(['turn-1'])
})
</script>

<art title="玩家導覽與通知" category="共用">
  <variant name="light" default>
    <PlayerShell v-bind="base">
      <LobbyScreen :public-rooms="[]" :my-rooms="[]" :loading="false" :busy="false" />
    </PlayerShell>
  </variant>
  <variant name="dark">
    <DarkTheme>
      <PlayerShell v-bind="base">
        <LobbyScreen :public-rooms="[]" :my-rooms="[]" :loading="false" :busy="false" />
      </PlayerShell>
    </DarkTheme>
  </variant>
  <variant name="notification-list" :play="checkNotificationList">
    <PlayerShell v-bind="notificationListProps">
      <LobbyScreen :public-rooms="[]" :my-rooms="[]" :loading="false" :busy="false" />
    </PlayerShell>
  </variant>
  <variant name="clear-notifications" :play="checkClearNotifications">
    <PlayerShell v-bind="clearNotificationsProps">
      <LobbyScreen :public-rooms="[]" :my-rooms="[]" :loading="false" :busy="false" />
    </PlayerShell>
  </variant>
  <variant name="many-notifications">
    <PlayerShell v-bind="manyNotificationsProps">
      <LobbyScreen :public-rooms="[]" :my-rooms="[]" :loading="false" :busy="false" />
    </PlayerShell>
  </variant>
  <variant name="empty-notifications" :play="checkEmptyNotifications">
    <PlayerShell v-bind="emptyNotificationsProps">
      <LobbyScreen :public-rooms="[]" :my-rooms="[]" :loading="false" :busy="false" />
    </PlayerShell>
  </variant>
  <variant name="interactions" :play="checkInteractions">
    <PlayerShell v-bind="base">
      <LobbyScreen :public-rooms="[]" :my-rooms="[]" :loading="false" :busy="false" />
    </PlayerShell>
  </variant>
</art>
