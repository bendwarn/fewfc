import { expect, test } from '@playwright/test'

test('卡牌文件列出由 Vue 元件推斷的屬性', async ({ page }) => {
  await page.goto('/__musea__/')
  await page.getByRole('link', { name: /^卡牌 \d+$/ }).click()
  await expect(page.getByRole('heading', { name: '卡牌', level: 1 })).toBeVisible()
  await page.getByRole('button', { name: 'Props', exact: true }).click()
  // 情境沒有指定 disabled，這個控制項必須由 Vue 元件推斷。
  await expect(page.getByRole('checkbox', { name: 'disabled' })).toBeVisible({ timeout: 20_000 })
})
