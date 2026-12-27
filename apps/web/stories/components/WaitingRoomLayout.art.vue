<script setup lang="ts">
import WaitingPreview from './WaitingPreview.vue'
import { within } from '@testing-library/dom'
import { userEvent } from '@testing-library/user-event'

const checkFourPlayerComputerFill = definePlay(async ({ canvasElement, expect }) => {
  const canvas = within(canvasElement)
  const start = canvas.getByRole('button', { name: '開始遊戲 →' })
  const fill = canvas.getByRole('checkbox', { name: /由電腦補位/ })
  expect(start.matches(':disabled')).toBe(true)
  await userEvent.click(fill)
  expect(start.matches(':disabled')).toBe(false)
  expect(canvas.getAllByText('開局時由電腦補位').length).toBe(2)
})
</script>

<art title="等待室版面" category="房間">
  <variant name="default" default>
    <WaitingPreview />
  </variant>
  <variant name="dark">
    <WaitingPreview dark />
  </variant>
  <variant name="four-players">
    <WaitingPreview four-players />
  </variant>
  <variant name="four-players-dark">
    <WaitingPreview dark four-players />
  </variant>
  <variant name="four-player-computer-fill" :play="checkFourPlayerComputerFill">
    <WaitingPreview four-players computer-fill />
  </variant>
  <variant name="four-player-computer-fill-dark">
    <WaitingPreview dark four-players computer-fill />
  </variant>
</art>
