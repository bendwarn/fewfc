<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import ReplayEventSheet from '../../app/components/ReplayEventSheet.vue'
import type { BattleRecordTimelineGroup } from '../../app/components/BattleRecordTimeline.vue'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'

defineArt(ReplayEventSheet)

const players = [
  { player: 'alice', displayName: '小明' },
  { player: 'bob', displayName: '小華' },
] as const

const recordEntries = [
  { id: 'turn-3-1', title: '小明發動烈焰陣', summary: '以火 3、水 2、木 1 組成陣法。' },
  { id: 'turn-3-2', title: '小華選擇承受傷害', summary: '我方隊伍生命值減少 18。' },
  ...Array.from({ length: 22 }, (_, index) => ({
    id: `turn-3-${index + 3}`,
    title: `第 ${index + 3} 筆對局紀錄`,
    summary: `記錄視角：第 ${index + 1} 次行動的結算內容。`,
  })),
]

const open = ref(false)
const perspective = ref('alice')
const trigger = ref<HTMLButtonElement | null>(null)
const groups = computed<BattleRecordTimelineGroup[]>(() => [
  {
    id: 'turn-3',
    title: '第 3 回合 · 小明',
    turnNumber: 3,
    entries: recordEntries.map(entry => ({
      ...entry,
      summary: `${entry.summary}（${perspective.value === 'alice' ? '小明' : '小華'}視角）`,
    })),
  },
  {
    id: 'turn-4',
    title: '第 4 回合 · 小華的回合',
    turnNumber: 4,
    entries: [],
  },
])
function close() {
  open.value = false
  void nextTick(() => trigger.value?.focus())
}

const checkPerspectiveAndFocus = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  const page = within(canvasElement.ownerDocument.body)
  const trigger = canvas.getByRole('button', { name: '開啟戰局紀錄' })
  await userEvent.click(trigger)
  const dialog = await page.findByRole('dialog', { name: '戰局紀錄' })
  const close = within(dialog).getByRole('button', { name: '關閉戰局紀錄' })
  const perspective = within(dialog).getByRole('combobox', { name: '重播視角' })
  const feed = dialog.querySelector<HTMLElement>('.replay-event-sheet-feed')
  if (!feed) throw new Error('缺少重播紀錄捲動區')
  expect(perspective).toBeVisible()
  expect(document.activeElement).toBe(close)
  await waitFor(() => expect(feed.scrollHeight > feed.clientHeight).toBe(true))
  await waitFor(() => expect(feed.scrollHeight - feed.scrollTop - feed.clientHeight <= 24).toBe(true))
  await userEvent.tab()
  expect(document.activeElement).toBe(perspective)
  await userEvent.selectOptions(perspective, 'bob')
  expect(perspective).toHaveValue('bob')
  feed.scrollTop = 0
  feed.dispatchEvent(new Event('scroll'))
  await waitFor(() => expect(feed.scrollTop).toBe(0))
  await userEvent.selectOptions(perspective, 'alice')
  expect(perspective).toHaveValue('alice')
  await waitFor(() => expect(feed.scrollTop).toBe(0))
  feed.scrollTop = feed.scrollHeight
  feed.dispatchEvent(new Event('scroll'))
  await waitFor(() => expect(feed.scrollHeight - feed.scrollTop - feed.clientHeight <= 24).toBe(true))
  await userEvent.selectOptions(perspective, 'bob')
  expect(perspective).toHaveValue('bob')
  await waitFor(() => expect(feed.scrollHeight - feed.scrollTop - feed.clientHeight <= 24).toBe(true))
  await userEvent.tab()
  expect(document.activeElement).toBe(close)
  await userEvent.click(close)
  expect(page.queryByRole('dialog', { name: '戰局紀錄' })).toBe(null)
  expect(document.activeElement).toBe(trigger)
  await userEvent.click(trigger)
  expect(await page.findByRole('dialog', { name: '戰局紀錄' })).toBeVisible()
})
</script>

<art title="重播手機紀錄面板" category="對局" tags="battlefield">
  <variant name="perspective-and-focus" default :play="checkPerspectiveAndFocus">
    <main class="replay-event-sheet-story">
      <button ref="trigger" type="button" aria-haspopup="dialog" @click="open = true">開啟戰局紀錄</button>
      <ReplayEventSheet
        :open="open"
        :perspective="perspective"
        :players="players"
        :groups="groups"
        :current-turn-number="4"
        @update:perspective="perspective = $event"
        @close="close"
      />
    </main>
  </variant>
</art>
