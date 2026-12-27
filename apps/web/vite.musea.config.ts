import { fileURLToPath } from 'node:url'
import tailwindcss from '@tailwindcss/vite'
import vue from '@vitejs/plugin-vue'
import { musea } from '@vizejs/vite-plugin-musea'
import { injectPlugin } from 'vite/rolldown/plugins'
import { defineConfig } from 'vite-plus'

const local = (path: string) => fileURLToPath(new URL(path, import.meta.url))

function importsFrom(source: string, names: string[]) {
  return Object.fromEntries(names.map(name => [name, [source, name] as [string, string]]))
}

// 畫廊單獨啟動，預覽的替身與測試資料不進入 Nuxt 或 Worker 的建置。
export default defineConfig({
  define: { 'import.meta.client': 'true', 'import.meta.dev': 'true' },
  resolve: {
    alias: {
      '~/lib/auth-client': local('./stories/mocks/auth-client.ts'),
      '~/composables/useColorTheme': local('./stories/mocks/useColorTheme.ts'),
      '~': local('./app'),
      '#shared': local('./shared'),
    },
  },
  plugins: [
    vue(),
    tailwindcss(),
    // 獨立畫廊只補上 app 省略的匯入，保留元件內的明確匯入。
    injectPlugin({
      ...importsFrom('vue', [
        'computed', 'inject', 'nextTick', 'onBeforeUnmount', 'onMounted', 'onScopeDispose',
        'provide', 'reactive', 'readonly', 'ref', 'shallowRef', 'watch', 'watchEffect',
      ]),
      ...importsFrom('vue-router', ['useRoute', 'useRouter', 'onBeforeRouteLeave', 'onBeforeRouteUpdate']),
      ...importsFrom(local('./stories/mocks/runtime.ts'), ['useState', 'useRuntimeConfig', 'definePageMeta', '$fetch']),
      useRealtimeSocket: [local('./stories/mocks/room-runtime.ts'), 'useRealtimeSocket'],
      useGameRoom: ['~/composables/useGameRoom', 'useGameRoom'],
      usePlayerSession: ['~/composables/usePlayerSession', 'usePlayerSession'],
      usePlayerNotifications: ['~/composables/usePlayerNotifications', 'usePlayerNotifications'],
    }, { include: /\/app\/.*\.(vue|ts)(\?|$)/ }),
    musea({
      include: ['stories/components/*.art.vue'],
      previewSetup: 'stories/preview.ts',
    }),
  ],
  build: { outDir: 'musea-static' },
})
