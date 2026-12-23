import preview from '../../.storybook/preview'
import { useColorTheme } from '../../.storybook/mocks/useColorTheme'
import { onBeforeUnmount } from 'vue'
import { expect, fn, userEvent, within } from 'storybook/test'
import type { PlayerNotification } from '#shared/game-room'
import PlayerShell from '~/components/PlayerShell.vue'
import LobbyScreen from '~/components/LobbyScreen.vue'

const turn: PlayerNotification = {
  id: 'turn-1', gameId: 'wood-duel', kind: 'yourTurn', message: '好友切磋：輪到你的回合。', createdAt: '2026-10-23T00:00:00Z',
}

const meta = preview.meta({
  title: '共用/玩家導覽與通知',
  component: PlayerShell,
  parameters: { layout: 'fullscreen' },
  args: {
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
  },
  render: args => ({
    components: { PlayerShell, LobbyScreen },
    setup: () => ({ args }),
    template: '<PlayerShell v-bind="args"><LobbyScreen :public-rooms="[]" :my-rooms="[]" :loading="false" :busy="false" /></PlayerShell>',
  }),
})

export const Light = meta.story()
export const Dark = meta.story({
  decorators: [story => ({
    components: { story },
    setup() {
      useColorTheme().setPreference('dark')
      onBeforeUnmount(() => { useColorTheme().setPreference('light') })
    },
    template: '<story />',
  })],
})
export const NotificationList = meta.story({
  args: { notifications: [], currentGameId: 'fire-duel' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const trigger = canvas.getByRole('button', { name: '檢視通知，2 則' })
    await userEvent.click(trigger)
    const list = canvas.getByRole('region', { name: '房間通知' })
    await expect(within(list).getAllByRole('listitem')).toHaveLength(2)
    await expect(within(list).getByRole('button', { name: /五行擂臺.*目前房間/ })).toBeDisabled()
    await expect(list.querySelector('time')).toHaveAttribute('datetime', turn.createdAt)
    await userEvent.tab()
    await expect(within(list).getByRole('button', { name: '全部清除' })).toHaveFocus()
    await userEvent.tab()
    await expect(within(list).getByRole('button', { name: /好友切磋/ })).toHaveFocus()
    await userEvent.keyboard('{Escape}')
    await expect(trigger).toHaveFocus()
    await expect(trigger).toHaveAttribute('aria-expanded', 'false')
    await expect(args.onDismiss).not.toHaveBeenCalled()
    await userEvent.click(trigger)
    const enable = canvas.getByRole('button', { name: '開啟瀏覽器通知' })
    await expect(args.onRequestBrowserPermission).not.toHaveBeenCalled()
    await userEvent.click(enable)
    await expect(args.onRequestBrowserPermission).toHaveBeenCalledOnce()
    await userEvent.tab()
    await expect(canvas.getByRole('button', { name: '小明的玩家選單' })).toHaveFocus()
    await expect(trigger).toHaveAttribute('aria-expanded', 'false')
    await userEvent.click(trigger)
    await userEvent.click(canvas.getByRole('button', { name: /好友切磋.*進入房間/ }))
    await expect(args.onOpenNotification).toHaveBeenCalledWith(turn.gameId)
    await expect(trigger).toHaveAttribute('aria-expanded', 'false')
  },
})
export const ClearNotifications = meta.story({
  args: { browserPermission: 'denied' },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    await userEvent.click(canvas.getByRole('button', { name: '檢視通知，2 則' }))
    await expect(canvas.getByText(/通知已遭封鎖/)).toBeVisible()
    const clear = canvas.getAllByRole('button', { name: '清除這則通知' })
    await expect(clear[1]).toHaveAccessibleDescription(turn.message)
    await userEvent.click(clear[1]!)
    await expect(args.onClearNotifications).toHaveBeenCalledWith([turn.id])
    await expect(clear[2]).toHaveFocus()
    await userEvent.click(canvas.getByRole('button', { name: '全部清除' }))
    await expect(args.onClearNotifications).toHaveBeenLastCalledWith(['removed-1', turn.id, 'start-1'])
    await expect(args.onOpenNotification).not.toHaveBeenCalled()
  },
})
export const ManyNotifications = meta.story({
  args: {
    notifications: [],
    retainedNotifications: Array.from({ length: 100 }, (_, index) => ({
      ...turn,
      id: `turn-${index}`,
      gameId: `room-${index}`,
      message: `「週末好友切磋第 ${100 - index} 桌」輪到你行動。`,
      createdAt: new Date(Date.parse(turn.createdAt) - index * 60_000).toISOString(),
    })),
  },
})
export const EmptyNotifications = meta.story({
  args: { notifications: [], retainedNotifications: [], browserPermission: 'granted' },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const trigger = canvas.getByRole('button', { name: '檢視通知，0 則' })
    await userEvent.click(trigger)
    await expect(canvas.getByText('目前沒有通知')).toBeVisible()
    await userEvent.click(canvas.getByRole('heading', { name: '大廳' }))
    await expect(trigger).toHaveAttribute('aria-expanded', 'false')
  },
})
export const Interactions = meta.story({
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement)
    const trigger = canvas.getByRole('button', { name: '小明的玩家選單' })
    await userEvent.click(trigger)
    await userEvent.click(canvas.getByRole('button', { name: '個人牌組' }))
    await expect(args.onNavigate).toHaveBeenCalledWith('/deck')
    await userEvent.click(trigger)
    await userEvent.keyboard('{Escape}')
    await expect(trigger).toHaveAttribute('aria-expanded', 'false')
    await expect(trigger).toHaveFocus()
    await userEvent.click(canvas.getByRole('button', { name: /好友切磋：輪到你的回合/ }))
    await expect(args.onOpenNotification).toHaveBeenCalledWith('wood-duel')
    await expect(canvas.getByRole('status')).toHaveTextContent('你已離開原來的房間。')
    await userEvent.click(canvas.getAllByRole('button', { name: '關閉通知' })[0]!)
    await expect(args.onDismiss).toHaveBeenCalledWith('turn-1')
  },
})
