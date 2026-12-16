import { definePreview } from '@storybook-vue/nuxt'
import docs from '@storybook/addon-docs'
import { useColorTheme } from './mocks/useColorTheme'
import catalog from '../stories/fixtures/rules-catalog.json'

export default definePreview({
  addons: [docs()],
  parameters: {
    nuxt: { endpoints: { '/api/rules/catalog': () => catalog } },
    layout: 'padded',
  },
  beforeEach: () => {
    useColorTheme().setPreference('system')
  },
  decorators: [story => ({
    components: { story },
    template: '<main style="min-height: 100vh; background: var(--app-canvas); color: var(--app-text)"><story /></main>',
  })],
})
