import preview from '../../.storybook/preview'
import PlayerShell from '~/components/PlayerShell.vue'
import RoomPage from '~/pages/rooms/[gameId].vue'
import { expect, userEvent, waitFor, within } from 'storybook/test'
import { mockNuxtImport } from '@storybook-vue/nuxt'
import { provide } from 'vue'
import { usePlayerNotifications, usePlayerSession } from '#imports'
import { playerNotificationsKey } from '~/lib/player-notifications-context'
import { configureRoom, releaseRoomQuery, roomQueryMode, useRealtimeSocket } from '../../.storybook/mocks/room-runtime'
import { createRoomPageFixture, type RoomPageScenario } from '../fixtures/room-page'

const meta = preview.meta({
  title: '頁面/正式房間', component: RoomPage, tags: ['ui-migration'],
  beforeEach() {
    mockNuxtImport('useRealtimeSocket', () => useRealtimeSocket)
  },
  parameters: { layout: 'fullscreen', nuxt: { route: '/rooms/story-room' } },
})

function room(scenario: RoomPageScenario) {
  return () => ({
    components: { RoomPage, PlayerShell },
    setup() {
      const userId = scenario === 'guest-waiting' ? 'bob' : scenario === 'observer-waiting' ? 'watcher-0' : 'player-story'
      const { response, offeredActions } = createRoomPageFixture(scenario)
      const name = response.metadata.members.find(member => member.userId === userId)?.displayName ?? '小明'
      usePlayerSession().setUser({ id: userId, name })
      provide(playerNotificationsKey, usePlayerNotifications())
      configureRoom(response, offeredActions)
      return { name }
    },
    template: scenario.endsWith('-waiting') || scenario.startsWith('mobile-battle')
      ? '<PlayerShell :display-name="name" connection-state="connected" :notifications="[]"><RoomPage /></PlayerShell>'
      : '<div style="display:flex;height:100dvh"><RoomPage /></div>',
  })
}

export const Actions = meta.story({ render: room('actions') })
export const Discard = meta.story({ render: room('discard') })
export const InitialPouch = meta.story({ render: room('initial-pouch') })
export const Chain = meta.story({ render: room('chain') })
export const CardChoice = meta.story({ render: room('card-choice') })
export const WaitingChoice = meta.story({ render: room('waiting-choice') })
export const PouchAbility = meta.story({ render: room('pouch-ability') })
export const FullWaiting = meta.story({ render: room('full-waiting') })
export const GuestWaiting = meta.story({ render: room('guest-waiting') })
export const ObserverWaiting = meta.story({ render: room('observer-waiting') })
export const TimedWaiting = meta.story({ render: room('timed-waiting') })
export const TimedPreparation = meta.story({ render: room('timed-preparation') })
export const TimedPlaying = meta.story({ render: room('timed-playing') })
export const MobileBattle = meta.story({ render: room('mobile-battle'), tags: ['story-only-visuals'] })
export const MobileBattleStatus = meta.story({ render: room('mobile-battle-status'), tags: ['story-only-visuals'] })
export const MobileBattleFinished = meta.story({ render: room('mobile-battle-finished'), tags: ['story-only-visuals'] })
export const NamedComputer = meta.story({ render: room('named-computer') })

export const ActionQueryStates = meta.story({
  render: room('actions'),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    const card = await canvas.findByRole('button', { name: '火 3' })
    const reveal = canvasElement.querySelector<HTMLElement>('.setup-reveal')
    if (reveal) await userEvent.click(reveal)
    roomQueryMode.value = 'pending'
    try {
      await userEvent.click(card)
      await waitFor(() => expect(canvas.getByText('處理中', { exact: true })).toBeVisible())
      releaseRoomQuery()
      const formation = await canvas.findByRole('button', { name: /^禁錮法陣/ })
      formation.focus()
      await expect(formation).toHaveFocus()
      await expect(formation).toHaveAccessibleDescription('所有其他玩家 1 回合內無法行動及抽牌。')
      await expect(await within(canvasElement.ownerDocument.body).findByRole('tooltip')).toHaveTextContent('所有其他玩家 1 回合內無法行動及抽牌')
      roomQueryMode.value = 'normal'
      await userEvent.click(card)
      await waitFor(() => expect(canvas.getByText('選擇手牌以尋找可用行動')).toBeVisible())
      roomQueryMode.value = 'error'
      await userEvent.click(card)
      await waitFor(() => expect(canvasElement.querySelector('.action-error')).toHaveTextContent('無法取得可用行動，請稍後再試。'))
      await expect(canvasElement.querySelector('.action-error')).not.toHaveTextContent(/500|Internal Server Error|query failed/)
    } finally {
      releaseRoomQuery()
      roomQueryMode.value = 'normal'
    }
  },
})
