import tailwindcss from '@tailwindcss/vite'

const appEnvironment = process.env.APP_ENV

if (!['development', 'staging', 'production'].includes(appEnvironment ?? '')) {
  throw new Error('APP_ENV must be development, staging, or production.')
}

// https://nuxt.com/docs/api/configuration/nuxt-config
export default defineNuxtConfig({
  modules: ['@nuxtjs/storybook'],
  // Nuxt 預設略過 story 檔，內嵌的 Storybook 需要掃描它們才能註冊 mockNuxtImport。
  ignore: ['!stories/**/*.stories.{ts,tsx}'],
  compatibilityDate: '2026-07-26',
  css: ['~/assets/css/main.css'],
  app: {
    head: {
      htmlAttrs: { lang: 'zh-Hant' },
      link: [
        { rel: 'icon', type: 'image/svg+xml', href: '/favicon.svg' },
        { rel: 'icon', type: 'image/x-icon', href: '/favicon.ico', sizes: '16x16 32x32 48x48' },
        { rel: 'apple-touch-icon', href: '/apple-touch-icon.png', sizes: '180x180' },
      ],
      meta: [
        { name: 'theme-color', content: '#f3f0e8', media: '(prefers-color-scheme: light)' },
        { name: 'theme-color', content: '#101512', media: '(prefers-color-scheme: dark)' },
      ],
      script: [{
        innerHTML: `try{const t=localStorage.getItem('fewfc-color-theme');if(t==='light'||t==='dark')document.documentElement.dataset.theme=t}catch{}`,
        tagPosition: 'head',
      }],
    },
  },
  devtools: { enabled: appEnvironment === 'development' },
  runtimeConfig: {
    public: {
      appEnv: appEnvironment,
    },
  },
  vite: {
    plugins: [tailwindcss()],
  },
  typescript: {
    tsConfig: {
      compilerOptions: {
        types: ['node', '@cloudflare/workers-types'],
      },
    },
  },
  nitro: {
    preset: 'cloudflare-module',
  },
})
