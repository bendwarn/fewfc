import type { EndpointHandler } from '@storybook-vue/nuxt'

// 框架的型別沿用 h3 v1，執行時則載入專案的 h3 v2。
export function storyRequest(event: Parameters<EndpointHandler>[0]): Request {
  const request: unknown = event.req
  if (!(request instanceof Request)) throw new Error('故事端點需要 h3 v2 的 Request')
  return request
}
