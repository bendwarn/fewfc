import { readFileSync } from 'node:fs'
import type { ArtFileInfo } from '@vizejs/vite-plugin-musea'

// 靜態預覽的檔名由 Musea 產生。情境和版面測試都從同一份建置清單取得網址。
const manifest = new URL('../../musea-static/__musea__/api/static.json', import.meta.url)
export const { arts, previews }: {
  arts: ArtFileInfo[]
  previews: Record<string, Record<string, string>>
} = JSON.parse(readFileSync(manifest, 'utf8'))

export function preview(component: string, variant: string) {
  const path = 'stories/components/' + component + '.art.vue'
  const url = previews[path]?.[variant]
  if (!url) throw new Error('找不到 Musea 預覽 ' + path + ' / ' + variant)
  return url
}
