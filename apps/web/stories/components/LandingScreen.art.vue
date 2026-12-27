<script setup lang="ts">
import LandingScreen from '../../app/components/LandingScreen.vue'
import DarkTheme from './DarkTheme.vue'
import { within } from '@testing-library/dom'

defineArt(LandingScreen)

const checkLight = definePlay(async ({ canvasElement, expect, waitFor }) => {
  const canvas = within(canvasElement)
  expect(canvas.getByRole('link', { name: /立即遊玩/ })).toHaveAttribute('href', '/rooms')
  expect(canvas.getByRole('link', { name: /進入線上對戰/ })).toHaveAttribute('href', '/rooms')
  expect(canvas.getByRole('link', { name: '了解玩法' })).toHaveAttribute('href', '#how-it-works')
  await waitFor(() => expect(canvas.getByRole('heading', { level: 1 })).toBeVisible())
})
</script>

<art title="首頁" category="頁面">
  <variant name="light" default :play="checkLight">
    <LandingScreen />
  </variant>
  <variant name="dark">
    <DarkTheme>
      <LandingScreen />
    </DarkTheme>
  </variant>
</art>
