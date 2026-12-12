import { expect, test } from '@playwright/test'

for (const viewport of [{ width: 390, height: 844 }, { width: 1440, height: 900 }]) {
  test(`裁判席可在 ${viewport.width}px 暫停、恢復及確認判棄權`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await page.goto(`/iframe.html?id=${encodeURIComponent('競賽-裁判席--live')}&viewMode=story`)
    const reason = page.getByLabel('裁判理由')
    const pause = page.getByRole('button', { name: '暫停時計' })
    const resume = page.getByRole('button', { name: '恢復時計' })
    await expect(pause).toBeDisabled()
    await reason.fill('裁判查核')
    await pause.click()
    await expect(resume).toBeDisabled()
    await reason.fill('繼續交手')
    await resume.click()
    await expect(pause).toBeDisabled()
    await reason.fill('等待判定')
    await pause.click()
    await page.locator('fieldset select').selectOption({ index: 1 })
    const submit = page.getByRole('button', { name: '確認判棄權' })
    await expect(submit).toBeDisabled()
    await reason.fill('確認棄權')
    await page.getByRole('checkbox').check()
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
    await submit.click()
    await expect(page.getByText('已判棄權，賽程已更新。')).toBeVisible()
  })
}
