import { expect, fastPageTest, setupFastTwoPlayerGame, test } from './fixtures'

fastPageTest('personal deck editor returns to the lobby from the account menu', async ({ page }) => {
  await page.getByRole('button', { name: /旅人-/ }).click()
  await page.getByRole('button', { name: '個人牌組', exact: true }).click()

  await expect(page).toHaveURL('/deck')
  await expect(page.getByRole('heading', { name: '個人牌組' })).toBeVisible()

  await page.getByRole('button', { name: '返回大廳', exact: true }).click()
  await expect(page).toHaveURL('/rooms')
  await expect(page.getByRole('heading', { name: '大廳', exact: true })).toBeVisible()
})

test('default room rules lock preconstructed decks and start personal piles', async ({ browser }) => {
  const game = await setupFastTwoPlayerGame(browser, {
    roomName: `個人牌組測試 ${Date.now()}`,
    enabledRuleModules: ['discard-retrieval', 'personal-deck', 'five-directions-legend'],
    activeMatch: false,
  })
  const { host, guest } = game

  try {
    await expect(host.getByLabel('棄牌回收')).toBeChecked()
    await expect(host.getByLabel('個人牌組')).toBeChecked()

    await expect(guest.getByLabel('棄牌回收')).toBeChecked()
    await expect(guest.getByLabel('個人牌組')).toBeChecked()
    await expect(guest.getByLabel('五方傳說')).toBeChecked()
    await expect(guest.getByLabel('個人牌組')).toBeDisabled()

    await game.start()

    const piles = host.locator('.seat-discard-control')
    await expect(piles).toHaveCount(2)
    for (const pile of await piles.all()) {
      await expect(pile.locator('.discard-deck-count')).toHaveText(/^庫\s*5[56]$/)
      await expect(pile.locator('.discard-ribbon')).toHaveText('棄牌 0')
    }
  } finally {
    await game.close()
  }
})
