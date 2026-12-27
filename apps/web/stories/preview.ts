/// <reference types="@vizejs/vite-plugin-musea/client" />
import type { App, Component } from 'vue'
import { createMemoryHistory, createRouter, RouterLink } from 'vue-router'
import { navigation, resetPreview } from './mocks/runtime'
import { useColorTheme } from './mocks/useColorTheme'
import '../app/assets/css/main.css'
import './preview.css'

const components = import.meta.glob<Component>('../app/components/*.vue', { eager: true, import: 'default' })

export default async function setup(app: App) {
  // 靜態預覽也要讓 Musea 接住渲染錯誤，避免空白元件被判定為掛載成功。
  app.config.throwUnhandledErrorInProduction = true
  resetPreview()
  document.documentElement.lang = 'zh-Hant'
  useColorTheme().setPreference('system')
  for (const [path, component] of Object.entries(components)) {
    app.component(path.split('/').pop()!.slice(0, -4), component)
  }
  const router = createRouter({
    history: createMemoryHistory(),
    routes: ['/rooms/:gameId', '/competitions/:id', '/replays/:replayId', '/:pathMatch(.*)*']
      .map(path => ({ path, component: { render: () => null } })),
  })
  await router.replace('/')
  app.use(router)
  app.component('NuxtLink', RouterLink)
  Object.assign(app.config.globalProperties, { clearError: ({ redirect }: { redirect: string }) => navigation(redirect) })
}
