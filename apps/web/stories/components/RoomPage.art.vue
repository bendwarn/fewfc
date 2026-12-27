<script setup lang="ts">
import RoomPreview from './RoomPreview.vue'
import { releaseRoomQuery, roomQueryMode } from '../mocks/room-runtime'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'

const checkActionQueryStates = definePlay(async ({ canvasElement, expect, waitFor }) => {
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
    expect(document.activeElement).toBe(formation)
    expect(formation).toHaveAttribute('aria-description', '所有其他玩家 1 回合內無法行動及抽牌。')
    expect(await within(canvasElement.ownerDocument.body).findByRole('tooltip')).toHaveTextContent(/所有其他玩家 1 回合內無法行動及抽牌/)
    roomQueryMode.value = 'normal'
    await userEvent.click(card)
    await waitFor(() => expect(canvas.getByText('選擇手牌以尋找可用行動')).toBeVisible())
    roomQueryMode.value = 'error'
    await userEvent.click(card)
    await waitFor(() => expect(canvasElement.querySelector('.action-error')).toHaveTextContent(/無法取得可用行動，請稍後再試。/))
    expect(canvasElement.querySelector('.action-error')).not.toHaveTextContent(/500|Internal Server Error|query failed/)
  } finally {
    releaseRoomQuery()
    roomQueryMode.value = 'normal'
  }
})
</script>

<art title="正式房間" category="頁面" tags="ui-migration,story-only-visuals">
  <variant name="actions" default>
    <RoomPreview scenario="actions" />
  </variant>
  <variant name="discard">
    <RoomPreview scenario="discard" />
  </variant>
  <variant name="initial-pouch">
    <RoomPreview scenario="initial-pouch" />
  </variant>
  <variant name="chain">
    <RoomPreview scenario="chain" />
  </variant>
  <variant name="card-choice">
    <RoomPreview scenario="card-choice" />
  </variant>
  <variant name="waiting-choice">
    <RoomPreview scenario="waiting-choice" />
  </variant>
  <variant name="pouch-ability">
    <RoomPreview scenario="pouch-ability" />
  </variant>
  <variant name="full-waiting">
    <RoomPreview scenario="full-waiting" />
  </variant>
  <variant name="guest-waiting">
    <RoomPreview scenario="guest-waiting" />
  </variant>
  <variant name="observer-waiting">
    <RoomPreview scenario="observer-waiting" />
  </variant>
  <variant name="timed-waiting">
    <RoomPreview scenario="timed-waiting" />
  </variant>
  <variant name="timed-preparation">
    <RoomPreview scenario="timed-preparation" />
  </variant>
  <variant name="timed-playing">
    <RoomPreview scenario="timed-playing" />
  </variant>
  <variant name="mobile-battle">
    <RoomPreview scenario="mobile-battle" />
  </variant>
  <variant name="mobile-battle-status">
    <RoomPreview scenario="mobile-battle-status" />
  </variant>
  <variant name="mobile-battle-finished">
    <RoomPreview scenario="mobile-battle-finished" />
  </variant>
  <variant name="named-computer">
    <RoomPreview scenario="named-computer" />
  </variant>
  <variant name="action-query-states" :play="checkActionQueryStates">
    <RoomPreview scenario="actions" />
  </variant>
</art>
