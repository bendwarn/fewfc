import { expect, test } from '@playwright/test'

test('卡牌文件列出由 Vue 元件推斷的屬性', async ({ page }) => {
  await page.goto(`/iframe.html?viewMode=docs&id=${encodeURIComponent('對局-卡牌--docs')}`)
  await expect(page.getByRole('heading', { name: '卡牌', level: 1 })).toBeVisible()
  // 開發伺服器首次載入時會非同步解析 Vue 元件。用 args 未指定的屬性驗證解析結果。
  await expect(page.getByRole('row', { name: /^disabled\b/ })).toBeVisible({ timeout: 20_000 })
})
