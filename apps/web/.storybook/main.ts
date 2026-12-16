import { fileURLToPath } from 'node:url'
import { defineMain } from '@storybook-vue/nuxt/node'
import { mergeConfig } from 'vite'

export default defineMain({
  stories: ['../stories/**/*.stories.@(ts|tsx)'],
  addons: ['@storybook/addon-docs', '@storybook/addon-mcp', '@storybook/addon-vitest'],
  framework: '@storybook-vue/nuxt',
  typescript: { docgenTsconfig: '../stories/tsconfig.json' },
  staticDirs: ['../public'],
  viteFinal(config) {
    return mergeConfig(config, {
      resolve: {
        alias: {
          '~/lib/auth-client': fileURLToPath(new URL('./mocks/auth-client.ts', import.meta.url)),
          '~/composables/useColorTheme': fileURLToPath(new URL('./mocks/useColorTheme.ts', import.meta.url)),
        },
      },
    })
  },
})
