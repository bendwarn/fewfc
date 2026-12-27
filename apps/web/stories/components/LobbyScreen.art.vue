<script setup lang="ts">
import LobbyStoryScreen from './LobbyStoryScreen.vue'
import DarkTheme from './DarkTheme.vue'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'
import { fn } from '@vitest/spy'

defineArt(LobbyStoryScreen)

type Props = InstanceType<typeof LobbyStoryScreen>['$props']

const base = {
  publicRooms: [
    { gameId: 'wood-duel', code: 'WD28AX', name: '山間切磋・歡迎新手', detail: '1 / 2 玩家 · 0 位觀戰者 · 等待開始', ruleSummary: '規則 5.17', actionLabel: '加入', hasNotification: false },
    { gameId: 'team-game', code: 'FA6K2M', name: '四人同行，一起組隊', detail: '3 / 4 玩家 · 1 位觀戰者 · 等待開始', ruleSummary: '規則 5.17', actionLabel: '加入', hasNotification: false },
    { gameId: 'watch-game', code: 'CF9P3R', name: '高手過招・觀戰席開放', detail: '2 / 2 玩家 · 3 位觀戰者 · 對局中', ruleSummary: '規則 5.16', actionLabel: '觀戰', hasNotification: false },
  ],
  myRooms: [
    { gameId: 'my-turn', code: 'ML57BQ', name: '週末好友局', detail: '2 / 2 玩家 · 0 位觀戰者 · 對局中', ruleSummary: '規則 5.17', actionLabel: '進入', hasNotification: true },
    { gameId: 'my-room', code: 'HE82TN', name: '小明的房間', detail: '1 / 2 玩家 · 0 位觀戰者 · 等待中', ruleSummary: '規則 5.17', actionLabel: '進入', hasNotification: false },
  ],
  busy: false,
  loading: false,
  onJoin: fn(), onOpen: fn(), onRefresh: fn(), onSubmit: fn(),
} satisfies Props
const emptyLobbyProps = { ...base, publicRooms: [], myRooms: [] } satisfies Props
const loadingLobbyProps = { ...base, loading: true, publicRooms: [], myRooms: [] } satisfies Props
const errorLobbyProps = { ...base, error: '無法取得公開房間，請稍後再試。', publicRooms: [], myRooms: [] } satisfies Props

const longRooms = base.publicRooms.map(room => ({
  ...room,
  name: '週末四人切磋賽，歡迎好友一起組隊測試新規則',
  ruleSummary: '規則 5.16 · 停用：棄牌回收、個人牌組、五方傳說、星辰圖記、英雄學派、精靈、江湖、匯流世代、黑暗微光、迴響、天劫、錦囊',
}))
const longRoomListProps = { ...base, publicRooms: longRooms, myRooms: longRooms } satisfies Props

const checkDarkLobby = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByRole('button', { name: '加入' }).matches(':disabled')).toBe(true)
  await userEvent.type(canvas.getByLabelText('房間代碼'), ' WD28AX ')
  await userEvent.click(canvas.getByRole('button', { name: '加入' }))
  expect(base.onJoin.mock.calls.at(-1)).toEqual(['WD28AX'])
  await userEvent.click(canvas.getByRole('button', { name: /山間切磋/ }))
  expect(base.onOpen.mock.calls.at(-1)).toEqual(['wood-duel'])
  await userEvent.click(canvas.getByRole('button', { name: /週末好友局/ }))
  expect(base.onOpen.mock.calls.at(-1)).toEqual(['my-turn'])
})

const checkEmptyLobby = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByText('目前沒有可加入的公開房間。')).toBeVisible()
  expect(canvas.getByText('尚未加入任何房間。')).toBeVisible()
  expect(canvas.getByRole('button', { name: '建立房間' }).matches(':disabled')).toBe(false)
})

const checkErrorLobby = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByRole('alert')).toHaveTextContent(/無法取得公開房間/)
  await userEvent.click(canvas.getByRole('button', { name: '重試' }))
  expect(errorLobbyProps.onRefresh.mock.calls.length > 0).toBe(true)
})

const checkCreateRoom = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const page = within(canvasElement.ownerDocument.body)
  const trigger = canvas.getByRole('button', { name: '建立房間' })
  await userEvent.click(trigger)
  const dialog = await page.findByRole('dialog', { name: '建立房間' })
  await waitFor(() => expect(document.activeElement).toBe(within(dialog).getByLabelText('房間名稱')))
  await userEvent.clear(within(dialog).getByLabelText('房間名稱'))
  await userEvent.type(within(dialog).getByLabelText('房間名稱'), '好友切磋')
  await userEvent.click(within(dialog).getByRole('button', { name: /團隊對戰/ }))
  await userEvent.click(within(dialog).getByRole('button', { name: '私人房間' }))
  expect(within(dialog).getByRole('button', { name: /團隊對戰/ })).toHaveAttribute('aria-pressed', 'true')
  expect(within(dialog).getByRole('button', { name: '不限時' })).toHaveAttribute('aria-pressed', 'true')
  await userEvent.click(within(dialog).getByRole('button', { name: '限時模式' }))
  expect(within(dialog).getByLabelText('操作時限')).toHaveValue('60')
  await userEvent.selectOptions(within(dialog).getByLabelText('操作時限'), '120')
  await userEvent.click(within(dialog).getByRole('button', { name: '建立房間 →' }))
  expect(base.onSubmit.mock.calls.at(-1)).toEqual([{ name: '好友切磋', mode: 'team', access: 'private', ruleVersion: '5.17', operationTimeLimitSeconds: 120 }])
  await waitFor(() => expect(document.activeElement).toBe(trigger))
})
</script>

<art title="完整大廳畫面" category="大廳">
  <variant name="dark-lobby" default :play="checkDarkLobby">
    <DarkTheme>
      <LobbyStoryScreen v-bind="base" />
    </DarkTheme>
  </variant>
  <variant name="light-lobby">
    <LobbyStoryScreen v-bind="base" />
  </variant>
  <variant name="empty-lobby" :play="checkEmptyLobby">
    <DarkTheme>
      <LobbyStoryScreen v-bind="emptyLobbyProps" />
    </DarkTheme>
  </variant>
  <variant name="loading-lobby">
    <DarkTheme>
      <LobbyStoryScreen v-bind="loadingLobbyProps" />
    </DarkTheme>
  </variant>
  <variant name="error-lobby" :play="checkErrorLobby">
    <DarkTheme>
      <LobbyStoryScreen v-bind="errorLobbyProps" />
    </DarkTheme>
  </variant>
  <variant name="create-room" :play="checkCreateRoom">
    <DarkTheme>
      <LobbyStoryScreen v-bind="base" />
    </DarkTheme>
  </variant>
  <variant name="long-room-list">
    <LobbyStoryScreen v-bind="longRoomListProps" />
  </variant>
</art>
