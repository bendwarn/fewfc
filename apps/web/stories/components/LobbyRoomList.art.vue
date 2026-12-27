<script setup lang="ts">
import LobbyRoomList from '../../app/components/LobbyRoomList.vue'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'
import { fn } from '@vitest/spy'

defineArt(LobbyRoomList)

type Props = InstanceType<typeof LobbyRoomList>['$props']

const base = {
  heading: '可加入房間', badge: 1, emptyMessage: '目前沒有公開房間', loading: false, busy: false,
  items: [{ gameId: 'game-public-1', code: 'AB12CD', name: '週末切磋', detail: '1/2 位玩家', ruleSummary: '規則版本 5.17', actionLabel: '加入 →', hasNotification: true }],
  onOpen: fn(),
} satisfies Props
const busyWhileOpeningProps = { ...base, busy: true } satisfies Props
const emptyProps = { ...base, badge: 0, items: [], emptyMessage: '目前沒有公開房間' } satisfies Props
const ruleSummaryOnlyWhenDifferentProps = {
  ...base,
  heading: '我的房間', badge: 2, emptyMessage: '尚未加入任何房間。', loading: false, busy: false,
  items: [
    { gameId: 'all-enabled', code: 'all-enab', name: '完整規則房', detail: '1 / 2 玩家 · 等待中', ruleSummary: '', actionLabel: '進入', hasNotification: true },
    { gameId: 'without-pouch', code: 'without-', name: '停用錦囊房', detail: '1 / 2 玩家 · 等待中', ruleSummary: '停用：錦囊', actionLabel: '進入', hasNotification: false },
  ],
} satisfies Props

const checkRoomWithNotification = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByRole('status', { name: '有房間通知' })).toBeVisible()
  await userEvent.click(canvas.getByRole('button', { name: /週末切磋/ }))
  expect(base.onOpen.mock.calls.at(-1)).toEqual(['game-public-1'])
})

const checkBusyWhileOpening = definePlay(async ({ canvasElement, expect }) => {
  expect(within(canvasElement).getByRole('button', { name: /週末切磋/ }).matches(':disabled')).toBe(true)
})

const checkEmpty = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByText('目前沒有公開房間')).toBeVisible()
  expect(canvas.queryByRole('button')).not.toBeInTheDocument()
})

const checkRuleSummaryOnlyWhenDifferent = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByRole('button', { name: /完整規則房/ })).not.toHaveTextContent(/停用：/)
  expect(canvas.getByRole('button', { name: /停用錦囊房/ })).toHaveTextContent(/停用：錦囊/)
  expect(canvas.getAllByText('1 / 2 玩家 · 等待中').length).toBe(2)
  expect(canvas.getAllByRole('button').length).toBe(2)
  expect(canvas.getByRole('status', { name: '有房間通知' })).toBeVisible()
})
</script>

<art title="公開房間清單" category="大廳">
  <variant name="room-with-notification" default :play="checkRoomWithNotification">
    <LobbyRoomList v-bind="base" />
  </variant>
  <variant name="busy-while-opening" :play="checkBusyWhileOpening">
    <LobbyRoomList v-bind="busyWhileOpeningProps" />
  </variant>
  <variant name="empty" :play="checkEmpty">
    <LobbyRoomList v-bind="emptyProps" />
  </variant>
  <variant name="rule-summary-only-when-different" :play="checkRuleSummaryOnlyWhenDifferent">
    <LobbyRoomList v-bind="ruleSummaryOnlyWhenDifferentProps" />
  </variant>
</art>
