import { expect, test, type Page } from '@playwright/test'
import { iphone16Pro } from './mobile-viewports'
import { preview } from './preview'

const fourPlayerStory = preview('BattlefieldBoard', 'four-player-player-view')
const twoPlayerStory = preview('BattlefieldBoard', 'two-player-live')
const visualStory = (name: string) => preview('BattlefieldScreen', name)

for (const { story, width, left, right } of [
  { story: 'two-player-always-expanded', width: 1366, left: ['對方隊伍 HP', 200], right: ['我方隊伍 HP', 167] },
  { story: 'four-player-live', width: 390, left: ['對方隊伍 HP', 132], right: ['我方隊伍 HP', 150] },
  { story: 'terminal-replay', width: 1366, left: ['對方隊伍 HP', 64], right: ['我方隊伍 HP', 0] },
  { story: 'four-player-observer', width: 390, left: ['第 1 隊隊伍 HP', 150], right: ['第 2 隊隊伍 HP', 132] },
] as const) {
  test(`team HP follows the ${story} perspective at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 })
    await page.goto(visualStory(story))

    const healthStrip = page.getByRole('group', { name: '隊伍生命值' })
    await expect(healthStrip.getByText(left[0].replace(/隊伍 HP$/, ''), { exact: true })).toBeVisible()
    await expect(healthStrip.getByText(right[0].replace(/隊伍 HP$/, ''), { exact: true })).toBeVisible()
    const meters = healthStrip.getByRole('meter')
    const leftMeter = meters.nth(0)
    const rightMeter = meters.nth(1)
    await expect(leftMeter).toHaveAccessibleName(left[0])
    await expect(rightMeter).toHaveAccessibleName(right[0])
    await expect(leftMeter).toHaveAttribute('aria-valuenow', String(left[1]))
    await expect(rightMeter).toHaveAttribute('aria-valuenow', String(right[1]))

    const labels = healthStrip.locator('.team-hp-label')
    const colors = await labels.evaluateAll(items => items.map(item => getComputedStyle(item).color))
    if (story === 'four-player-observer') {
      expect(colors[0]).toBe(colors[1])
    } else {
      expect(colors[0]).not.toBe(colors[1])
      if (width === 390) {
        const seats = page.locator('.seat-meta')
        await expect(seats.getByText('對方', { exact: true }).first()).toHaveCSS('color', colors[0]!)
        await expect(seats.getByText('我方', { exact: true })).toHaveCSS('color', colors[1]!)
      }
    }

    const leftBox = (await leftMeter.boundingBox())!
    const rightBox = (await rightMeter.boundingBox())!
    expect(leftBox.x + leftBox.width).toBeLessThanOrEqual(rightBox.x)
  })
}

for (const viewport of [{ width: 1672, height: 941 }, { width: 1366, height: 768 }, iphone16Pro.viewport, { width: 390, height: 844 }]) {
  test(`composed battlefield keeps selected cards and actions reachable at ${viewport.width}`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await page.goto(visualStory('wood-two-player-visual'))
    const capsuleParts = page.locator('.turn-capsule-heading > *')
    await expect(capsuleParts).toHaveCount(3)
    const centers = await capsuleParts.evaluateAll(es => es.map(e => {
      const rect = e.getBoundingClientRect()
      return rect.y + rect.height / 2
    }))
    expect(Math.max(...centers) - Math.min(...centers)).toBeLessThan(2)
    // 操作區進場時會整體上移，標題與選項須在同一幀量測。
    const groups = page.locator('.battle-action-group')
    await expect(groups).toHaveCount(2)
    const gaps = await groups.evaluateAll(elements => elements.map(group => {
      const label = group.querySelector('.battle-action-label')!.getBoundingClientRect()
      const options = group.querySelector('.battle-action-options')!.getBoundingClientRect()
      return { vertical: options.top - label.bottom, horizontal: label.left - options.right }
    }))
    for (const gap of gaps) {
      expect(viewport.width <= 600 ? gap.vertical : gap.horizontal).toBeGreaterThanOrEqual(0)
    }
    const hand = page.locator('.seat-bottom .seat-hand')
    const cards = hand.locator('.playing-card')
    await expect(cards).toHaveCount(5)
    await expect(page.locator('.seat-top .compact-hand-count')).toHaveCount(0)
    const firstBack = await page.locator('.seat-top .seat-hand-backs img').first().boundingBox()
    const ownFirstCard = await cards.first().boundingBox()
    if (viewport.width > 600) expect(Math.abs(firstBack!.x - ownFirstCard!.x)).toBeLessThan(1)
    else expect(ownFirstCard!.width).toBeGreaterThanOrEqual(58)
    const secondBack = await page.locator('.seat-top .seat-hand-backs img').nth(1).boundingBox()
    expect(firstBack!.height).toBeGreaterThanOrEqual(56)
    expect(firstBack!.height).toBeLessThan(ownFirstCard!.height)
    expect(firstBack!.width / firstBack!.height).toBeCloseTo(2 / 3, 1)
    expect(secondBack!.x).toBeGreaterThanOrEqual(firstBack!.x + firstBack!.width)
    if (viewport.width > 900) {
      const opponent = await page.locator('.seat-top').boundingBox()
      const formation = await page.locator('.formation-field').boundingBox()
      const actions = await page.locator('.action-dock-slot').boundingBox()
      expect(opponent!.x).toBe(formation!.x)
      expect(opponent!.width).toBe(formation!.width)
      expect(actions!.y).toBe(opponent!.y)
      expect(actions!.x).toBeGreaterThan(opponent!.x + opponent!.width)
      expect(actions!.y + actions!.height).toBe(formation!.y + formation!.height)
    }
    expect(await hand.evaluate(element => element.scrollWidth - element.clientWidth)).toBe(0)
    if (viewport.width <= 600) {
      const identity = (await page.locator('.seat-bottom .player-detail-toggle').boundingBox())!
      expect(identity.height).toBeGreaterThanOrEqual(44)
      expect(identity.y + identity.height).toBeLessThanOrEqual(ownFirstCard!.y)
    } else {
      const identity = (await page.locator('.seat-bottom .player-identity').boundingBox())!
      expect(ownFirstCard!.x - identity.x - identity.width).toBeLessThanOrEqual(14)
    }
    await cards.nth(2).click()
    await expect(cards.nth(2)).toHaveClass(/selected/)

    // 選牌上浮後仍在手牌捲動區內，焦點與插畫不會被裁掉。
    await expect.poll(async () => {
      const selected = await cards.nth(2).boundingBox()
      const area = await hand.boundingBox()
      return Boolean(selected && area && selected.y >= area.y
        && selected.y + selected.height <= area.y + area.height
        && selected.y + selected.height <= viewport.height)
    }).toBe(true)

    const action = page.getByRole('button', { name: '轉職', exact: true })
    await action.scrollIntoViewIfNeeded()
    await expect(action).toBeInViewport()
    const ownSeat = await page.locator('.seat-bottom').boundingBox()
    const actionBox = await action.boundingBox()
    expect(actionBox!.y + actionBox!.height).toBeLessThanOrEqual(ownSeat!.y)
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0)
  })
}

for (const { story, count } of [
  { story: 'two-player-full-opponent-hand', count: 5 },
  { story: 'two-player-clear-wind-choice', count: 1 },
]) {
  for (const viewport of [iphone16Pro.viewport, { width: 901, height: 768 }, { width: 1024, height: 941 }, { width: 1366, height: 768 }]) {
    test(`雙人對戰的對手有 ${count} 張手牌時，牌背仍可辨識且不遮住個人牌堆（${viewport.width}px）`, async ({ page }) => {
      await page.setViewportSize(viewport)
      await page.goto(visualStory(story))
      const seat = page.locator('.seat-top')
      const hand = seat.getByRole('img', { name: `小華的手牌 ${count} 張` })
      await expect(hand.locator('img')).toHaveCount(count)
      await expect(seat.getByRole('button', { name: /公開手牌/ })).toHaveCount(0)
      if (story === 'two-player-clear-wind-choice') {
        await expect(page.locator('.turn-phase')).toHaveText('晴風萬里選牌中')
      }
      const row = (await seat.boundingBox())!
      const pile = (await seat.locator('.seat-discard-control').boundingBox())!
      const cards = await hand.locator('img').evaluateAll(images => images.map(img => img.getBoundingClientRect()))
      expect(cards[0]!.height).toBeGreaterThanOrEqual(56)
      expect(cards[0]!.top).toBeGreaterThanOrEqual(row.y)
      expect(cards[0]!.bottom).toBeLessThanOrEqual(row.y + row.height)
      expect(cards.at(-1)!.right).toBeLessThanOrEqual(pile.x)
      for (let i = 1; i < cards.length; i++) {
        expect(cards[i]!.left - cards[i - 1]!.left).toBeGreaterThanOrEqual(8)
      }
      expect(await hand.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1)
    })
  }
}

test('回收牌在個人牌堆頂時，詳情只把它列為牌堆公開牌', async ({ page }) => {
  await page.setViewportSize(iphone16Pro.viewport)
  await page.goto(visualStory('two-player-full-opponent-hand'))
  await page.getByRole('button', { name: '查看小華的詳細資訊' }).click()
  const detail = page.getByRole('dialog', { name: '小華的對局資訊' })
  await expect(detail.locator('.player-detail-facts > div').filter({ hasText: '牌堆中的公開牌' }).locator('dd')).toHaveText('火 3')
  await expect(detail.getByRole('region', { name: '已公開手牌' })).toHaveCount(0)
})

for (const width of [1024, 1366, 1672]) {
  test(`desktop long hand fits without scrolling at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 941 })
    await page.goto(visualStory('long-hand-visual'))
    const hand = page.locator('.seat-bottom .seat-hand')
    const cards = hand.locator('.playing-card')
    await expect(cards).toHaveCount(10)
    expect(await hand.evaluate(element => element.scrollWidth - element.clientWidth)).toBe(0)
    await cards.last().click()
    await expect(cards.last()).toHaveClass(/selected/)
    const handBox = await hand.boundingBox()
    const lastCard = await cards.last().boundingBox()
    expect(lastCard!.x + lastCard!.width).toBeLessThanOrEqual(handBox!.x + handBox!.width)
    expect(await hand.evaluate(element => element.scrollLeft)).toBe(0)
  })
}

test('long hands can scroll to and select the last card without moving the board', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto(visualStory('long-hand-visual'))
  const hand = page.locator('.seat-bottom .seat-hand')
  const lastCard = hand.locator('.playing-card').last()
  const before = await page.locator('.seat-bottom').boundingBox()
  await lastCard.click()
  await expect(lastCard).toHaveClass(/selected/)
  await expect(lastCard).toBeInViewport()
  expect(await hand.evaluate(element => element.scrollLeft)).toBeGreaterThan(0)
  expect(await page.locator('.seat-bottom').boundingBox()).toEqual(before)
})

test('mobile four-player story keeps three compact opponents and own hand in the viewport', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto(fourPlayerStory)

  const battlefield = page.locator('.battlefield')
  await expect(battlefield).toHaveClass(/four-player/)

  const opponents = battlefield.locator('.player-seat:not(.seat-bottom)')
  await expect(opponents).toHaveCount(3)
  const opponentBoxes = await opponents.evaluateAll(elements => elements.map((element) => {
    const rect = element.getBoundingClientRect()
    return { x: rect.x, y: rect.y, height: rect.height }
  }))
  expect(new Set(opponentBoxes.map(candidate => Math.round(candidate.y))).size).toBe(1)
  expect(new Set(opponentBoxes.map(candidate => Math.round(candidate.height))).size).toBe(1)
  expect(opponentBoxes[0]!.x).toBeLessThan(opponentBoxes[1]!.x)
  expect(opponentBoxes[1]!.x).toBeLessThan(opponentBoxes[2]!.x)
  await expect(opponents.locator('.avatar:visible')).toHaveCount(0)
  await expect(opponents.locator('.compact-hand-count')).toHaveCount(3)
  await expect(opponents.locator('.seat-hand-backs')).toHaveCount(0)

  const center = await battlefield.locator('.center-stack').boundingBox()
  const ownSeat = await battlefield.locator('.seat-bottom').boundingBox()
  expect(center).not.toBeNull()
  expect(ownSeat).not.toBeNull()
  expect(center!.y + center!.height).toBeLessThanOrEqual(ownSeat!.y + 1)
  await expect(battlefield.locator('.seat-bottom .seat-hand .playing-card')).not.toHaveCount(0)

  const overflow = await page.evaluate(() => ({
    pageHorizontal: document.documentElement.scrollWidth - document.documentElement.clientWidth,
    pageVertical: document.documentElement.scrollHeight - window.innerHeight,
    boardHorizontal: document.querySelector('.battlefield')!.scrollWidth
      - document.querySelector('.battlefield')!.clientWidth,
    boardVertical: document.querySelector('.battlefield')!.scrollHeight
      - document.querySelector('.battlefield')!.clientHeight,
  }))
  expect(overflow.pageHorizontal).toBeLessThanOrEqual(0)
  expect(overflow.pageVertical).toBeLessThanOrEqual(1)
  expect(overflow.boardHorizontal).toBeLessThanOrEqual(0)
  expect(overflow.boardVertical).toBeLessThanOrEqual(0)
})

test('desktop two-player story aligns the opponent with the formation and keeps the own hand full width', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 })
  await page.goto(twoPlayerStory)

  const battlefield = page.locator('.battlefield')
  await expect(battlefield).not.toHaveClass(/four-player/)
  await expect(battlefield.locator('.seat-left, .seat-right')).toHaveCount(0)

  const board = await battlefield.boundingBox()
  const top = await battlefield.locator('.seat-top').boundingBox()
  const formation = await battlefield.locator('.formation-field').boundingBox()
  const actions = await battlefield.locator('.action-dock-slot').boundingBox()
  const bottom = await battlefield.locator('.seat-bottom').boundingBox()
  expect(board).not.toBeNull()
  expect(top).not.toBeNull()
  expect(bottom).not.toBeNull()
  expect(top!.width).toBe(formation!.width)
  expect(top!.x).toBe(formation!.x)
  expect(actions!.y).toBe(top!.y)
  expect(actions!.height).toBeGreaterThan(formation!.height)
  expect(bottom!.width).toBeGreaterThan(board!.width * .85)
  expect(top!.y).toBeLessThan(bottom!.y)

  const overflow = await page.evaluate(() => ({
    horizontal: document.documentElement.scrollWidth - document.documentElement.clientWidth,
    vertical: document.documentElement.scrollHeight - window.innerHeight,
  }))
  expect(overflow.horizontal).toBeLessThanOrEqual(0)
  expect(overflow.vertical).toBeLessThanOrEqual(1)
})

for (const width of [1366, 390]) {
  test(`opponent information stays accessible without resizing the player row at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 })
    await page.goto(visualStory('expanded-opponent-hand'))
    const opponents = page.locator('.seat-top')
    if (width === 390) {
      const current = page.locator('.seat-top[aria-current="true"]')
      await expect(opponents.locator('.compact-hand-count')).toHaveCount(3)
      await expect(current.locator('.compact-hand-count')).toHaveText('手牌 5')
      const before = await current.boundingBox()
      await current.getByRole('button', { name: '查看小華的詳細資訊' }).click()
      const detail = page.getByRole('dialog', { name: '小華的對局資訊' })
      await expect(detail.locator('.player-detail-facts > div').filter({ hasText: '錦囊' }).locator('dd')).toHaveText('覆蓋牌')
      await detail.getByRole('button', { name: '關閉詳情' }).click()
      await expect(detail).toBeHidden()
      expect(await current.boundingBox()).toEqual(before)
      return
    }
    const active = opponents.filter({ has: page.locator('.seat-hand-backs') })
    await expect(active).toHaveCount(1)
    await expect(active).toHaveAttribute('aria-current', 'true')
    await expect(active.locator('.seat-hand-backs img')).toHaveCount(5)
    await expect(active.locator('.compact-hand-count')).toHaveCount(0)
    await expect(opponents.filter({ hasNot: page.locator('.seat-hand-backs') }).locator('.compact-hand-count')).toHaveCount(2)
    const before = await opponents.evaluateAll(es => es.map(e => {
      const r = e.getBoundingClientRect()
      return { name: e.getAttribute('aria-label')?.split('，')[0], y: r.y, height: r.height }
    }))
    expect(new Set(before.map(r => r.height)).size).toBe(1)
    const seat = await active.boundingBox()
    const backs = await active.locator('.seat-hand-backs').boundingBox()
    const playerInfo = active.getByRole('group', { name: '小華的玩家資訊' })
    const identity = await playerInfo.boundingBox()
    expect(backs!.x - identity!.x - identity!.width).toBeLessThanOrEqual(6)
    expect(backs!.x).toBeGreaterThanOrEqual(identity!.x + identity!.width)
    expect(backs!.y).toBeGreaterThanOrEqual(seat!.y)
    expect(backs!.y + backs!.height).toBeLessThanOrEqual(seat!.y + seat!.height)
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0)

    expect(await playerInfo.evaluate(element => element.scrollHeight - element.clientHeight)).toBeGreaterThan(0)
    await playerInfo.hover()
    await page.mouse.wheel(0, 180)
    await expect.poll(() => playerInfo.evaluate(element => element.scrollTop)).toBeGreaterThan(0)
    await expect(playerInfo.getByText('錦囊・覆蓋牌', { exact: true })).toBeInViewport({ ratio: 1 })
    expect(await active.boundingBox()).toEqual(seat)
    await playerInfo.press('Home')
    await expect.poll(() => playerInfo.evaluate(element => element.scrollTop)).toBe(0)

    if (width > 900) {
      await page.getByRole('button', { name: '切換回合提示' }).click()
      await expect(opponents.filter({ has: page.locator('.seat-hand-backs') })).toHaveCount(0)
      await expect(page.locator('.seat-bottom')).toHaveClass(/is-expanded/)
      const after = await opponents.evaluateAll(es => es.map(e => {
        const r = e.getBoundingClientRect()
        return { name: e.getAttribute('aria-label')?.split('，')[0], y: r.y, height: r.height }
      }))
      expect(after).toEqual(before)
    }
  })
}

test('two-player seats stay expanded across turns and the current player capsule loops', async ({ page }) => {
  await page.setViewportSize({ width: 1366, height: 768 })
  await page.goto(visualStory('two-player-always-expanded'))
  await expect(page.locator('.player-seat.is-expanded')).toHaveCount(2)
  await expect(page.locator('.seat-top .seat-hand-backs img')).toHaveCount(4)
  const capsule = page.locator('.turn-capsule')
  await expect(capsule).toHaveCSS('animation-iteration-count', 'infinite')
  await page.getByRole('button', { name: '切換回合提示' }).click()
  await expect(page.locator('.player-seat.is-expanded')).toHaveCount(2)
  await expect(page.locator('.seat-top .seat-hand-backs img')).toHaveCount(4)
  await expect(capsule).toHaveCSS('animation-name', 'none')
  const meters = page.getByRole('group', { name: '隊伍生命值' }).getByRole('meter')
  await expect(meters.first()).toHaveAccessibleName('對方隊伍 HP')
})

test('desktop header reveals on proximity or keyboard focus without moving the battlefield', async ({ page }) => {
  await page.setViewportSize({ width: 1366, height: 768 })
  await page.goto(visualStory('desktop-reveal-header'))
  const header = page.locator('.site-header')
  const board = page.locator('.battlefield')
  await page.mouse.move(600, 400)
  await expect(header).toHaveCSS('opacity', '0')
  const before = await board.boundingBox()
  await page.mouse.move(600, 2)
  await expect(header).toHaveCSS('opacity', '1')
  expect(await board.boundingBox()).toEqual(before)
  await page.mouse.move(600, 400)
  await expect(header).toHaveCSS('opacity', '0')
  await header.getByRole('button', { name: '回到大廳' }).focus()
  await expect(header).toHaveCSS('opacity', '1')
  expect(await board.boundingBox()).toEqual(before)
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await expect(page.locator('.turn-capsule')).toHaveCSS('animation-name', 'none')
})

test('手機戰場可展開導覽，點擊外側收起時牌桌位置保持不變', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto(visualStory('desktop-reveal-header'))
  const header = page.locator('.site-header')
  const trigger = page.getByRole('button', { name: '更多功能' })
  await expect(trigger).toBeVisible()
  await expect(header).toBeHidden()
  const board = page.locator('.battlefield')
  const before = await board.boundingBox()
  await trigger.click()
  await expect(header).toBeVisible()
  await expect(trigger).toHaveAttribute('aria-expanded', 'true')
  expect(await board.boundingBox()).toEqual(before)
  await page.locator('.turn-capsule').click()
  await expect(header).toBeHidden()
  expect(await board.boundingBox()).toEqual(before)
})

const phoneBattle = preview('RoomPage', 'mobile-battle')
const battleWithStatus = preview('RoomPage', 'mobile-battle-status')

test('桌面座位只顯示一次姓名與回合資訊，棄牌仍可辨識所屬玩家', async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 720 })
  await page.goto(battleWithStatus)
  const own = page.locator('.seat-bottom')
  await expect(own).toHaveAccessibleName('YunShan，我方，回合玩家')
  await expect(own.locator('.team-label')).toHaveCount(0)
  await expect(own.locator('.player-identity')).not.toContainText(/回合中|職業・/)
  await expect(page.locator('.turn-capsule')).toContainText('你的回合')
  await expect(page.locator('.seat-top .team-label')).toHaveText(['對方', '我方', '對方'])
  await expect(page.locator('.seat-top .player-heading svg')).toHaveCount(3)
  await expect(page.locator('.player-seat .discard-ribbon')).toHaveText(Array(4).fill('棄牌 1'))
  await expect(page.locator('.player-seat .discard-pile-label, .player-seat .avatar')).toHaveCount(0)
  const names = page.locator('.player-heading strong')
  await expect(names).toHaveCount(4)
  expect(await names.evaluateAll(items => items.every(item => item.scrollWidth <= item.clientWidth))).toBe(true)
  const pile = page.getByRole('button', { name: /查看溫映星（電腦）的棄牌詳情/ })
  await pile.click()
  const dialog = page.getByRole('dialog', { name: /溫映星（電腦）目前棄牌 1/ })
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: '關閉詳情' }).click()
  await expect(pile).toBeFocused()
})

test('手機有無星辰時，兩隊血量數字都在各自區塊的正中央', async ({ page }) => {
  for (const story of [phoneBattle, battleWithStatus]) {
    await page.setViewportSize({ width: 393, height: 694 })
    await page.goto(story)
    const teams = page.locator('.portrait-table .team-hp-card')
    await expect(teams).toHaveCount(2)
    await page.evaluate(async () => { await document.fonts.ready })
    for (const width of [393, 320]) {
      await page.setViewportSize({ width, height: 694 })
      const offsets = await teams.evaluateAll(cards => cards.map(card => {
        const box = card.getBoundingClientRect()
        const range = document.createRange()
        range.selectNodeContents(card.querySelector('.team-hp-value')!)
        const text = range.getBoundingClientRect()
        return Math.abs((text.left + text.right - box.left - box.right) / 2)
      }))
      expect(Math.max(...offsets)).toBeLessThan(1)
    }
  }
})

test('星辰依隊伍顯示，精靈依玩家顯示，只有溢出的文字會捲動', async ({ page }) => {
  await page.setViewportSize({ width: 393, height: 694 })
  await page.goto(battleWithStatus)
  await expect(page.locator('.team-star')).toHaveText(['金星‧太白', '木星‧歲星'])
  await expect(page.getByRole('meter', { name: '我方隊伍 HP' })).toHaveAccessibleDescription('星辰・木星‧歲星')
  const own = page.locator('.seat-bottom')
  const opponent = page.locator('.seat-top').filter({ hasText: '溫映星' })
  await expect(own.locator('.player-spirit')).toHaveText('水精靈・靈力 4 / 6')
  await expect(opponent.locator('.player-detail-toggle')).toHaveAccessibleDescription(/對方 暗行者 火精靈\s*・靈力 2 \/ 6/)
  await expect(page.locator('.seat-top').filter({ hasText: '喬觀瀾' }).locator('.player-spirit')).toHaveCount(0)
  await page.evaluate(async () => { await document.fonts.ready })
  const statuses = page.locator('.battle-status-text')
  const hasMotion = () => statuses.evaluateAll(els => els.map(el => el.getAnimations({ subtree: true }).length > 0))
  await expect.poll(hasMotion).toEqual([false, false, false, false, false])

  await page.setViewportSize({ width: 320, height: 568 })
  await expect.poll(() => opponent.locator('.status-marquee').count()).toBe(1)
  const overflow = await statuses.evaluateAll(els => els.map(el => el.firstElementChild!.clientWidth > el.clientWidth))
  await expect.poll(hasMotion).toEqual(overflow)
  await expect(own.locator('.status-marquee')).toHaveCount(0)
  await expect(opponent.locator('.player-spirit')).toBeInViewport({ ratio: 1 })
  await expect(opponent.locator('.discard-pile-trigger')).toBeInViewport({ ratio: 1 })
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0)
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await expect.poll(hasMotion).toEqual([false, false, false, false, false])
  await expect(opponent.locator('.player-spirit')).toHaveCSS('overflow-x', 'auto')
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  await page.setViewportSize({ width: 430, height: 830 })
  await expect(page.locator('.status-marquee')).toHaveCount(0)
  await opponent.locator('.player-detail-toggle').click()
  const detail = page.getByRole('dialog', { name: /溫映星.*對局資訊/ })
  await expect(detail).toContainText('金星‧太白')
  await expect(detail).toContainText('火精靈・靈力 2 / 6')
})

test('手機有精靈時仍維持單列資訊，姓名與棄牌不受擠壓', async ({ page }) => {
  await page.goto(battleWithStatus)
  for (const viewport of [{ width: 393, height: 694 }, { width: 320, height: 568 }]) {
    await page.setViewportSize(viewport)
    const own = page.locator('.seat-bottom .player-detail-toggle')
    const opponent = page.locator('.seat-top').filter({ hasText: '溫映星' })
    await expect(own.locator('.player-spirit')).toBeVisible()
    await page.evaluate(async () => { await document.fonts.ready })
    for (const row of [
      own.locator('.seat-title, .seat-profession, .seat-pouch, .player-spirit'),
      opponent.locator('.seat-title, .seat-meta b'),
      opponent.locator('.seat-profession, .player-spirit'),
    ]) {
      const centers = await row.evaluateAll(elements => elements.map(element => {
        const rect = element.getBoundingClientRect()
        return rect.y + rect.height / 2
      }))
      expect(centers.length).toBeGreaterThan(1)
      expect(Math.max(...centers) - Math.min(...centers)).toBeLessThan(2)
    }
    const names = page.locator('.seat-title strong')
    await expect(names).toHaveCount(4)
    expect(await names.evaluateAll(elements => elements.every(el => el.scrollWidth <= el.clientWidth))).toBe(true)
    const spirit = (await own.locator('.player-spirit').boundingBox())!
    const discard = (await page.locator('.seat-bottom .discard-pile-trigger').boundingBox())!
    expect(spirit.x + spirit.width).toBeLessThanOrEqual(discard.x)
    expect(discard.width).toBeGreaterThanOrEqual(44)
  }
})

test('桌機未展開的座位也能直接看到精靈和靈力', async ({ page }) => {
  await page.goto(battleWithStatus)
  const spirits = page.locator('.seat-top:not(.is-expanded) .player-spirit')
  await expect(spirits).toHaveText(['火精靈・靈力 2 / 6', '土精靈・靈力 6 / 6'])
  for (const width of [1366, 920]) {
    await page.setViewportSize({ width, height: 768 })
    for (const spirit of await spirits.all()) await expect(spirit).toBeInViewport({ ratio: 1 })
  }
  await page.goto(phoneBattle)
  await expect(page.locator('.player-seat')).toHaveCount(4)
  await expect(page.locator('.battle-status-text')).toHaveCount(0)
})

test('滑鼠移過手牌不放大，按住左鍵移動才切換大牌，放開不選牌', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto(phoneBattle)
  const cards = page.locator('.seat-hand .playing-card')
  const preview = page.locator('.game-card-preview')
  await cards.first().hover()
  await cards.nth(2).hover()
  await expect(preview).toBeHidden()
  await page.mouse.down()
  await cards.nth(1).hover()
  await expect(preview).toHaveText('水 2')
  await cards.nth(2).hover()
  await expect(preview).toHaveText('火 4')
  await page.mouse.up()
  await expect(preview).toBeHidden()
  await expect(cards.nth(2)).toHaveAttribute('aria-pressed', 'false')
  await cards.first().hover()
  await expect(preview).toBeHidden()
  await page.mouse.down()
  await expect(preview).toHaveText('木 1')
  await page.keyboard.press('Escape')
  await expect(preview).toBeHidden()
  await page.mouse.up()
  await expect(cards.first()).toHaveAttribute('aria-pressed', 'false')
  await cards.first().click()
  await expect(cards.first()).toHaveAttribute('aria-pressed', 'true')
  await expect(preview).toBeHidden()
  await page.keyboard.press('Tab')
  await expect(cards.nth(1)).toBeFocused()
  await expect(preview).toBeHidden()
  await page.keyboard.down('Space')
  await expect(preview).toHaveText('水 2')
  await page.keyboard.up('Space')
  await expect(preview).toBeHidden()
  await expect(cards.nth(1)).toHaveAttribute('aria-pressed', 'false')
  await page.keyboard.press('Space')
  await expect(cards.nth(1)).toHaveAttribute('aria-pressed', 'true')
})

test.describe('手牌觸控預覽', () => {
  test.use({ hasTouch: true, viewport: { width: 393, height: 694 } })
  test.skip(({ browserName }) => browserName !== 'chromium', '以 Chromium 的觸控輸入測試瀏覽器原生手勢')

  async function touchInput(page: Page) {
    const input = await page.context().newCDPSession(page)
    type Point = { x: number, y: number }
    return {
      start: (point: Point) => input.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] }),
      move: (point: Point) => input.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [point] }),
      end: () => input.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }),
      cancel: () => input.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] }),
    }
  }

  test('不必長按就能滑過多張手牌，放開不選牌，下一次輕點可選牌', async ({ page }) => {
    await page.goto(phoneBattle)
    const hand = page.locator('.seat-hand')
    const cards = hand.locator('.playing-card')
    const preview = page.locator('.game-card-preview')
    await expect(cards).toHaveCount(5)
    await expect(page.locator('.setup-reveal')).toBeHidden()
    const positions = await cards.evaluateAll(items => items.map(el => {
      const rect = el.getBoundingClientRect()
      return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 }
    }))
    const finger = await touchInput(page)
    await finger.start(positions[0]!)
    await expect(preview).toBeHidden()
    for (const [index, label] of [[1, '水 2'], [4, '金 5'], [2, '火 4']] as const) {
      await finger.move(positions[index]!)
      await expect(preview).toHaveText(label)
      await expect(cards.nth(index)).toHaveClass(/is-previewed/)
    }
    const gap = { x: (positions[2]!.x + positions[3]!.x) / 2, y: positions[2]!.y }
    await finger.move(gap)
    await expect(preview).toHaveText('火 4')
    const box = (await preview.boundingBox())!
    expect(box.y + box.height).toBeLessThan((await hand.boundingBox())!.y)
    await finger.end()
    await expect(preview).toBeHidden()
    await expect(hand.locator('[aria-pressed="true"]')).toHaveCount(0)
    await cards.nth(2).tap()
    await expect(cards.nth(2)).toHaveAttribute('aria-pressed', 'true')
    await expect(preview).toBeHidden()

    await finger.start(positions[2]!)
    await expect(preview).toHaveText('火 4')
    await finger.move(positions[1]!)
    await expect(preview).toHaveText('水 2')
    await finger.cancel()
    await expect(preview).toBeHidden()
    await expect(cards.nth(2)).toHaveAttribute('aria-pressed', 'true')

    await finger.start(positions[1]!)
    await expect(preview).toHaveText('水 2')
    await finger.end()
    await expect(preview).toBeHidden()
    await expect(hand.locator('[aria-pressed="true"]')).toHaveCount(1)
  })

  test('長手牌直接滑動會捲動並預覽，長按後換牌時牌列固定', async ({ page }) => {
    await page.goto(visualStory('long-hand-visual'))
    const hand = page.locator('.seat-hand')
    const cards = hand.locator('.playing-card')
    const preview = page.locator('.game-card-preview')
    await expect(cards).toHaveCount(10)
    await expect(page.locator('.setup-reveal')).toBeHidden()
    const finger = await touchInput(page)
    const rect = (await cards.nth(3).boundingBox())!
    const origin = { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 }
    const scrollLeft = () => hand.evaluate(el => el.scrollLeft)
    const waitForScrollEnd = await hand.evaluateHandle(el => {
      const done = new Promise<void>(resolve => el.addEventListener('scrollend', () => resolve(), { once: true }))
      return () => done
    })
    await finger.start(origin)
    for (const distance of [20, 40, 65, 100, 140]) {
      await finger.move({ ...origin, x: origin.x - distance })
    }
    await expect.poll(scrollLeft).toBeGreaterThan(0)
    await expect(preview).toBeVisible()
    await finger.end()
    await expect(preview).toBeHidden()

    // 慣性捲動後原座標可能落在牌縫，重新選兩張完整可見的牌。
    await waitForScrollEnd.evaluate(done => done())
    const [target, held] = await hand.evaluate(el => {
      const bounds = el.getBoundingClientRect()
      return Array.from(el.querySelectorAll('.playing-card')).flatMap(card => {
        const box = card.getBoundingClientRect()
        if (box.left < bounds.left || box.right > bounds.right) return []
        return [{ id: card.getAttribute('data-card-id')!, center: { x: box.x + box.width / 2, y: box.y + box.height / 2 } }]
      })
    })
    if (!target || !held) throw new Error('牌列中沒有兩張完整可見的手牌')
    await finger.start(held.center)
    await expect(preview).toBeVisible()
    await expect(hand.locator('.is-previewed')).toHaveAttribute('data-card-id', held.id)
    const before = await scrollLeft()
    await finger.move(target.center)
    await expect(hand.locator('.is-previewed')).toHaveAttribute('data-card-id', target.id)
    expect(await scrollLeft()).toBe(before)
    await finger.end()
    await expect(preview).toBeHidden()
    await expect(hand.locator('[aria-pressed="true"]')).toHaveCount(0)
  })
})

for (const viewport of [{ width: 393, height: 694 }, { width: 320, height: 568 }, { width: 1280, height: 720 }]) {
  test(`能力說明浮現時按鈕、陣法與手牌保持原位（${viewport.width}px）`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await page.goto(phoneBattle)
    const ability = page.getByRole('button', { name: /秘計‧離山/ })
    await expect(ability).toBeVisible()
    await expect(page.locator('.setup-reveal')).toBeHidden()
    // 首次載入的字型會改變按鈕文字寬度，等排版完成再比對互動前後的位置。
    await page.evaluate(async () => { await document.fonts.ready })
    const positions = () => page.locator('.formation-cards, .battle-action-options button, .action-panel, .seat-bottom .seat-hand')
      .evaluateAll(elements => elements.map(el => el.getBoundingClientRect().toJSON()))
    const before = await positions()
    await ability.hover()
    const detail = page.getByRole('tooltip')
    await expect(detail).toBeVisible()
    await expect(ability).toHaveAccessibleDescription('點擊後立即發動。')
    expect(await positions()).toEqual(before)
    await expect(detail).toBeInViewport({ ratio: 1 })
    const button = (await ability.boundingBox())!
    const hint = (await detail.boundingBox())!
    expect(hint.y + hint.height <= button.y || hint.y >= button.y + button.height).toBe(true)
    await page.mouse.move(0, viewport.height - 1)
    await expect(detail).toBeHidden()
    await ability.focus()
    await expect(detail).toBeVisible()
    expect(await positions()).toEqual(before)
    await page.keyboard.press('Escape')
    await expect(detail).toBeHidden()
    await expect(ability).toBeFocused()

    for (const card of [
      page.locator('.seat-bottom .featured-discard-card'),
      page.locator('.formation-card').first(),
      page.locator('.seat-bottom .seat-hand .playing-card').first(),
    ]) {
      const rect = await card.boundingBox()
      await card.hover()
      await card.evaluate(el => Promise.all(el.getAnimations().map(animation => animation.finished)))
      expect(await card.boundingBox()).toEqual(rect)
    }
  })
}

for (const viewport of [{ width: 393, height: 694 }, { width: 320, height: 568 }]) {
  test(`手機自己的資訊等距排列，棄牌固定在右上角（${viewport.width}px）`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await page.goto(phoneBattle)
    const seat = page.locator('.seat-bottom')
    const details = seat.locator('.player-detail-toggle')
    await expect(details).toHaveAccessibleDescription(/已連線.*晴風士.*錦囊 土 5/)
    await expect(details).not.toContainText('我方')
    await expect(page.locator('.seat-top .seat-meta .ally')).toHaveText('我方')
    await page.evaluate(async () => { await document.fonts.ready })
    const title = (await details.locator('.seat-title').boundingBox())!
    const profession = (await details.locator('.seat-profession').boundingBox())!
    const pouch = (await details.locator('.seat-pouch').boundingBox())!
    const gap = profession.x - title.x - title.width
    expect(gap).toBeGreaterThan(0)
    expect(pouch.x - profession.x - profession.width).toBeCloseTo(gap, 0)

    const pile = seat.locator('.discard-pile-trigger')
    const seatRect = (await seat.boundingBox())!
    const pileRect = (await pile.boundingBox())!
    expect(pileRect.y - seatRect.y).toBeCloseTo(4)
    expect(seatRect.x + seatRect.width - pileRect.x - pileRect.width).toBeCloseTo(4)
    await pile.click({ position: { x: 15, y: 35 } })
    const dialog = page.getByRole('dialog', { name: /YunShan.*棄牌/ })
    await expect(dialog).toBeVisible()
    await dialog.getByRole('button', { name: '關閉詳情' }).click()
    await expect(pile).toBeFocused()
    expect(await pile.boundingBox()).toEqual(pileRect)
  })

  test(`手機四人對局的詳情、公開手牌與棄牌可各自操作，選牌後仍看得到行動（${viewport.width}px）`, async ({ page }) => {
    await page.setViewportSize(viewport)
    await page.goto(phoneBattle)
    const seat = page.locator('.seat-top').filter({ hasText: '梁星渡' })
    const details = seat.locator('.player-detail-toggle')
    const known = seat.locator('.compact-hand-button')
    const pile = seat.locator('.discard-pile-trigger')
    for (const target of [details, known, pile]) {
      await expect(target).toBeInViewport({ ratio: 1 })
      const rect = (await target.boundingBox())!
      expect(Math.min(rect.width, rect.height)).toBeGreaterThanOrEqual(44)
    }
    const top = (await details.boundingBox())!
    const left = (await known.boundingBox())!
    const right = (await pile.boundingBox())!
    expect(top.y + top.height).toBeLessThanOrEqual(Math.min(left.y, right.y))
    expect(left.x + left.width).toBeLessThanOrEqual(right.x)
    const piles = page.locator('.seat-discard-control .discard-pile-trigger')
    await expect(piles).toHaveCount(4)
    for (const trigger of await piles.all()) {
      const button = (await trigger.boundingBox())!
      await expect(trigger).toHaveCSS('border-top-width', '0px')
      const ribbon = trigger.locator('.discard-ribbon')
      await expect(ribbon).toHaveText('棄牌 1')
      const strip = (await ribbon.boundingBox())!
      expect(strip.x).toBeCloseTo(button.x)
      expect(strip.width).toBeCloseTo(button.width)
      expect(strip.y + strip.height).toBeCloseTo(button.y + button.height)
      const thumbnail = trigger.locator('.featured-discard-card')
      await expect(thumbnail).toBeInViewport({ ratio: 1 })
      const card = (await thumbnail.boundingBox())!
      expect(Math.min(button.width, button.height)).toBeGreaterThanOrEqual(44)
      expect(card.width / card.height).toBeCloseTo(2 / 3, 1)
      expect(card.x).toBeGreaterThanOrEqual(button.x)
      expect(card.y).toBeGreaterThanOrEqual(button.y)
      expect(card.x + card.width).toBeLessThanOrEqual(button.x + button.width)
      expect(card.y + card.height).toBeLessThanOrEqual(button.y + button.height)
    }
    await known.click()
    const handDetails = page.getByRole('dialog', { name: /梁星渡.*公開手牌/ })
    await expect(handDetails).toBeVisible()
    await handDetails.getByRole('button', { name: '關閉詳情' }).click()
    await pile.click()
    const discardDetails = page.getByRole('dialog', { name: /梁星渡.*棄牌/ })
    await expect(discardDetails).toBeVisible()
    await discardDetails.getByRole('button', { name: '關閉詳情' }).click()

    const abilities = page.locator('.battle-action-options button')
    await expect(abilities).toHaveCount(3)
    for (const ability of await abilities.all()) {
      await expect(ability).toBeInViewport({ ratio: 1 })
      expect((await ability.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    }
    const hand = page.locator('.seat-bottom .seat-hand')
    const cards = hand.locator('.playing-card')
    await expect(cards).toHaveCount(5)
    expect(await hand.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0)
    const index = cards.nth(2).locator('.card-index')
    await expect(index).toHaveText('火 4')
    await expect(index).toHaveCSS('top', '0px')
    await expect(index).toHaveCSS('right', '0px')
    const before = (await cards.nth(2).boundingBox())!
    expect(before.width).toBeGreaterThanOrEqual(viewport.width === 393 ? 58 : 44)
    await cards.nth(2).click()
    await expect(cards.nth(2)).toHaveAttribute('aria-pressed', 'true')
    await expect(cards.nth(2).locator('.game-card-selected')).toBeInViewport({ ratio: 1 })
    await expect(page.locator('.selection-count')).toHaveText('已選 1 張')
    await expect(page.locator('.selection-count')).toBeInViewport({ ratio: 1 })
    await expect(page.locator('.action-candidates button').first()).toBeInViewport({ ratio: 1 })
    await expect(page.locator('.mobile-event-summary')).toBeInViewport({ ratio: 1 })
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0)
  })
}

test('手機對局的外觀、通知、帳號與戰局紀錄皆可展開', async ({ page }) => {
  await page.setViewportSize({ width: 393, height: 694 })
  await page.goto(phoneBattle)
  const more = page.getByRole('button', { name: '更多功能' })
  await more.click()
  await expect(page.locator('.site-header .brand')).toBeHidden()
  for (const [button, panel] of [
    ['.theme-selector-trigger', '.theme-selector-menu'],
    ['.notification-trigger', '.notification-panel'],
    ['.profile-button', '.profile-menu'],
  ] as const) {
    await page.locator(button).click()
    await expect(page.locator(panel)).toBeInViewport({ ratio: 1 })
    await page.locator(button).click()
  }
  await more.click()
  const record = page.locator('.mobile-event-summary')
  await expect(record).toContainText('木 1 移動到新的區域。')
  await record.click()
  const sheet = page.getByRole('dialog', { name: '戰局紀錄' })
  await expect(sheet).toContainText('木 1 移動到新的區域。')
  await sheet.getByRole('button', { name: '關閉戰局紀錄' }).click()
  await expect(sheet).toBeHidden()
})

test('極矮畫面可捲動陣法與操作區，手牌與紀錄保持原位', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 460 })
  await page.goto(phoneBattle)
  const center = page.locator('.center-stack')
  const own = page.locator('.seat-bottom')
  const before = await own.boundingBox()
  await expect(center.locator('.formation-card').first()).toBeInViewport({ ratio: 1 })
  await center.evaluate(el => { el.scrollTop = el.scrollHeight })
  await expect(center.locator('.action-prompt')).toBeInViewport({ ratio: 1 })
  expect(await own.boundingBox()).toEqual(before)
  await expect(page.locator('.mobile-event-summary')).toBeInViewport({ ratio: 1 })
})
