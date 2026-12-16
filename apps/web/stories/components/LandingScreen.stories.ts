import preview from '../../.storybook/preview'
import { useColorTheme } from '../../.storybook/mocks/useColorTheme'
import { onBeforeUnmount } from 'vue'
import { expect, waitFor, within } from 'storybook/test'
import LandingScreen from '~/components/LandingScreen.vue'

const meta = preview.meta({
  title: '頁面/首頁',
  component: LandingScreen,
  parameters: { layout: 'fullscreen' },
})

export const Light = meta.story({
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement)
    await expect(canvas.getByRole('link', { name: /立即遊玩/ })).toHaveAttribute('href', '/rooms')
    await expect(canvas.getByRole('link', { name: /進入線上對戰/ })).toHaveAttribute('href', '/rooms')
    await expect(canvas.getByRole('link', { name: '了解玩法' })).toHaveAttribute('href', '#how-it-works')
    await waitFor(() => expect(canvas.getByRole('heading', { level: 1 })).toBeVisible())
  },
})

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
