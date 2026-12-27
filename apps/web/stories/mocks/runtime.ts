import { fn } from '@vitest/spy'
import { createFetch } from 'ofetch'
import { ref, type Ref } from 'vue'
import catalog from '../fixtures/rules-catalog.json'

const state = new Map<string, Ref>()
const endpoints = new Map<string, (request: Request) => unknown>()

export const navigation = fn<(path: string) => void>()
export const useRuntimeConfig = () => ({ public: { appEnv: 'development' } })
export function definePageMeta() {}

export function useState<T>(key: string, initial: () => T) {
  if (!state.has(key)) state.set(key, ref(initial()))
  return state.get(key) as Ref<T>
}

export function registerEndpoint(path: string, handle: (request: Request) => unknown) {
  endpoints.set(path, handle)
}

export function resetPreview() {
  state.clear()
  navigation.mockClear()
  endpoints.clear()
  registerEndpoint('/api/rules/catalog', () => catalog)
}

// 每個預覽只使用自己註冊的端點，未定義的請求不會送往真實服務。
export const $fetch = createFetch({
  fetch: Object.assign(async (input: RequestInfo | URL, init?: RequestInit) => {
    const request = new Request(input, init)
    const path = new URL(request.url).pathname
    const handle = endpoints.get(path)
    if (!handle) throw new Error('未設定預覽端點：' + path)
    const result = await handle(request)
    return result instanceof Response ? result : Response.json(result)
  }, { preconnect() {} }),
})
