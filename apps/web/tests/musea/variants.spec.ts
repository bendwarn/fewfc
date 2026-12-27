import { basename } from 'node:path'
import { expect, test } from '@playwright/test'
import { arts, preview } from './preview'

if (!arts.length) throw new Error('找不到 Musea 情境')

for (const art of arts) {
  for (const variant of art.variants) {
    test(art.metadata.title + ' / ' + variant.name, async ({ page }) => {
      const errors: Error[] = []
      page.on('pageerror', error => errors.push(error))
      await page.goto(preview(basename(art.path, '.art.vue'), variant.name))
      await expect(page.locator('.musea-variant[data-v-app]')).toHaveAttribute('data-variant', variant.name)

      // Musea 的內建執行器只跑有 play 的情境，這裡也驗收其餘情境能正常掛載。
      if (variant.play) {
        await page.evaluate(async () => {
          const run = Reflect.get(window, '__museaRunPlay')
          if (typeof run !== 'function') throw new Error('找不到 Musea 互動測試')
          await run()
        })
      }
      expect(errors).toEqual([])
    })
  }
}
