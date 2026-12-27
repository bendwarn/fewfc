<script setup lang="ts">
import RoomSettingsDialog from '../../app/components/RoomSettingsDialog.vue'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'
import { fn } from '@vitest/spy'

defineArt(RoomSettingsDialog)

type Props = InstanceType<typeof RoomSettingsDialog>['$props']

const base = {
  ruleVersion: '5.17',
  name: '週末友誼賽',
  mode: 'duel',
  access: 'private',
  busy: false,
} satisfies Props
const publicTeamRoomProps = { ...base, mode: 'team', access: 'public' } satisfies Props
const timedTeamRoomProps = { ...base, mode: 'team', access: 'public', operationTimeLimitSeconds: 60 } satisfies Props
const selectTestVersionProps = { ...base, 'onUpdate:ruleVersion': fn() } satisfies Props
const submittingProps = { ...base, busy: true } satisfies Props

const checkSelectTestVersion = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement.ownerDocument.body)
  await userEvent.click(await canvas.findByText(/規則版本 5.17/))
  await userEvent.click(canvas.getByRole('radio', { name: '測試' }))
  expect(selectTestVersionProps['onUpdate:ruleVersion'].mock.calls.at(-1)).toEqual(['測試'])
})
</script>

<art title="建立房間設定" category="房間">
  <variant name="private-duel" default>
    <RoomSettingsDialog v-bind="base" />
  </variant>
  <variant name="public-team-room">
    <RoomSettingsDialog v-bind="publicTeamRoomProps" />
  </variant>
  <variant name="timed-team-room">
    <RoomSettingsDialog v-bind="timedTeamRoomProps" />
  </variant>
  <variant name="select-test-version" :play="checkSelectTestVersion">
    <RoomSettingsDialog v-bind="selectTestVersionProps" />
  </variant>
  <variant name="submitting">
    <RoomSettingsDialog v-bind="submittingProps" />
  </variant>
</art>
