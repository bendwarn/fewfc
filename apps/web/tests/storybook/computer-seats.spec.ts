import { expect, test } from '@playwright/test'

test('手機 2v2 戰場顯示電腦玩家的姓名和身分', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const id = encodeURIComponent('頁面-正式房間--named-computer')
  await page.goto(`/iframe.html?id=${id}&viewMode=story`)
  const reveal = page.locator('.setup-reveal')
  await expect(reveal).toContainText('葉知弦（電腦）')
  await reveal.click({ position: { x: 4, y: 4 } })
  await expect(reveal).toBeHidden()
  for (const label of ['葉知弦（電腦）', '聞溪（電腦）', '梁星渡（電腦）']) {
    const seat = page.getByRole('button', { name: `查看${label}的詳細資訊` })
    await expect(seat.locator('svg')).toBeVisible()
    const name = seat.locator('strong')
    await expect(name).toHaveText(label.replace('（電腦）', ''))
    await expect(name).toBeVisible()
    await expect(name).toBeInViewport()
    expect(await name.evaluate(element => element.scrollWidth <= element.clientWidth)).toBe(true)
  }
  const screenshot = testInfo.outputPath('named-computer.png')
  await page.screenshot({ path: screenshot })
  await testInfo.attach('電腦玩家姓名', { path: screenshot, contentType: 'image/png' })
})

for (const { name, width, height, story } of [
  { name: '桌面淺色', width: 1280, height: 720, story: 'four-player-computer-fill' },
  { name: '手機深色', width: 390, height: 844, story: 'four-player-computer-fill-dark' },
]) {
  test(`${name}的等待室可預覽補位並開始遊戲`, async ({ page }, testInfo) => {
    await page.setViewportSize({ width, height })
    const id = encodeURIComponent(`房間-等待室版面--${story}`)
    await page.goto(`/iframe.html?id=${id}&viewMode=story`)
    const panel = page.locator('.waiting-panel')
    await expect(panel).toBeVisible()
    const fill = panel.getByRole('checkbox', { name: /由電腦補位/ })
    const start = panel.getByRole('button', { name: '開始遊戲 →' })
    await fill.uncheck()
    await expect(start).toBeDisabled()
    await fill.check()
    await expect(start).toBeEnabled()
    await expect(panel.getByText('開局時由電腦補位', { exact: true })).toHaveCount(2)
    await expect(panel.getByText('開局時補上 2 席', { exact: true })).toBeVisible()
    const box = (await panel.boundingBox())!
    expect(box.x).toBeGreaterThanOrEqual(0)
    expect(box.x + box.width).toBeLessThanOrEqual(width)
    if (width <= 600) await expect(panel).toBeInViewport({ ratio: 1 })
    await expect(start).toBeInViewport({ ratio: 1 })
    const screenshot = testInfo.outputPath('computer-seats.png')
    await page.screenshot({ path: screenshot })
    await testInfo.attach('等待室補位', { path: screenshot, contentType: 'image/png' })
  })
}
