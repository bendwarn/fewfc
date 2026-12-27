<script setup lang="ts">
import DiscardPileControl from '../../app/components/DiscardPileControl.vue'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'
import { fn } from '@vitest/spy'

defineArt(DiscardPileControl)

type Props = InstanceType<typeof DiscardPileControl>['$props']

const base = { owner: null, count: 4, deckCount: 37, unavailable: false, open: true, onToggle: fn() } satisfies Props
const sharedPileWithLastDiscardProps = { ...base, featuredCard: { id: 18, label: '火 3 級', element: 'Fire', level: 3, secretStrategies: [] } } satisfies Props
const unavailablePileProps = { ...base, count: 0, deckCount: 45, unavailable: true, open: false, featuredCard: undefined } satisfies Props
const playerPileWithoutPreviewProps = { ...base, owner: 'p1', ownerLabel: '甲', count: 2, deckCount: 18, unavailable: false, open: false, featuredCard: undefined } satisfies Props
const historicalPreviewOnUnavailablePileProps = {
  ...base,
  count: 0, deckCount: 45, unavailable: true, open: false,
  featuredCard: { id: 18, label: '火 3 級', element: 'Fire', level: 3, secretStrategies: [] },
} satisfies Props

const checkSharedPileWithLastDiscard = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  const trigger = canvas.getByRole('button', { name: '查看共用棄牌詳情。目前棄牌 4 張，牌庫 37 張。上回合棄牌：火 3 級' })
  expect(canvas.getByRole('img', { name: /火 3 級/ })).toBeVisible()
  expect(trigger).toHaveAttribute('aria-expanded', 'true')
  await userEvent.click(trigger)
  expect(sharedPileWithLastDiscardProps.onToggle.mock.calls.length).toBe(1)
})

const checkUnavailablePile = definePlay(async ({ canvasElement, expect }) => {
  const trigger = within(canvasElement).getByRole('button', { name: '查看共用棄牌詳情。目前棄牌 0 張，牌庫 45 張' })
  expect(trigger.matches(':disabled')).toBe(true)
  expect(trigger).toHaveAttribute('aria-disabled', 'true')
  expect(trigger).toHaveAttribute('aria-expanded', 'false')
  await userEvent.click(trigger)
  expect(unavailablePileProps.onToggle.mock.calls.length).toBe(0)
})

const checkPlayerPileWithoutPreview = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  const trigger = canvas.getByRole('button', { name: '查看甲的棄牌詳情。目前棄牌 2 張，牌庫 18 張' })
  expect(canvas.getByText('甲的棄牌')).toBeVisible()
  expect(canvas.getByRole('button', { name: /目前棄牌 2 張，牌庫 18 張/ })).toBeVisible()
  expect(canvas.queryByRole('img')).not.toBeInTheDocument()
  await userEvent.click(trigger)
  expect(playerPileWithoutPreviewProps.onToggle.mock.calls.length).toBe(1)
})

const checkHistoricalPreviewOnUnavailablePile = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  const trigger = canvas.getByRole('button', { name: /查看共用棄牌詳情/ })
  expect(trigger).toHaveAttribute('aria-disabled', 'true')
  expect(trigger.matches(':disabled')).toBe(false)
  await userEvent.click(trigger)
  expect(historicalPreviewOnUnavailablePileProps.onToggle.mock.calls.length).toBe(0)
})
</script>

<art title="棄牌區控制" category="對局">
  <variant name="shared-pile-with-last-discard" default :play="checkSharedPileWithLastDiscard">
    <DiscardPileControl v-bind="sharedPileWithLastDiscardProps" />
  </variant>
  <variant name="unavailable-pile" :play="checkUnavailablePile">
    <DiscardPileControl v-bind="unavailablePileProps" />
  </variant>
  <variant name="player-pile-without-preview" :play="checkPlayerPileWithoutPreview">
    <DiscardPileControl v-bind="playerPileWithoutPreviewProps" />
  </variant>
  <variant name="historical-preview-on-unavailable-pile" :play="checkHistoricalPreviewOnUnavailablePile">
    <DiscardPileControl v-bind="historicalPreviewOnUnavailablePileProps" />
  </variant>
</art>
