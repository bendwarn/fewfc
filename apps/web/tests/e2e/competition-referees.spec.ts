import { createCompetitionAnnouncementDraftFixture } from '../fixtures/competition-announcement'
import { expect, gotoAppRoute, signInAnonymously, test } from './fixtures'

test('發起人預設執法，指定其他帳號後交棒，撤銷最後一人後接回', async ({ page, browser, baseURL }) => {
  const other = await browser.newContext({ baseURL })
  try {
    await signInAnonymously(other, '裁判')
    const { user } = await (await other.request.get('/api/auth/get-session')).json()
    const registrationDeadline = (Math.floor(Date.now() / 60_000) + 10) * 60_000
    const response = await page.request.post('/api/competitions', {
      data: createCompetitionAnnouncementDraftFixture({
        teamSize: 1, registrationDeadline, checkInDeadline: registrationDeadline + 6 * 60_000,
      }),
    })
    expect(response.ok(), await response.text()).toBe(true)
    const { competitionId } = await response.json()
    const path = '/competitions/' + encodeURIComponent(competitionId)
    const reviewPath = '/api' + path + '/reviews'
    const reviews = await page.request.get(reviewPath)
    expect(reviews.ok(), await reviews.text()).toBe(true)
    expect(await reviews.json()).toMatchObject({ competitionId, organizer: true, history: [], choices: [] })
    const preview = { matchId: 'missing', stageId: 'missing', reason: '核對', action: { type: 'rematch' } }
    expect((await other.request.post(reviewPath, { data: { preview } })).status()).toBe(403)
    expect((await page.request.post(reviewPath, { data: { preview: { ...preview, callerUserId: user.id } } })).status()).toBe(400)
    const readDesk = async () => (await (await other.request.get('/api' + path + '/referees')).json()).desk
    await gotoAppRoute(page, path)
    const desk = page.getByRole('region', { name: '裁判席' })
    await expect(desk).toContainText('由你擔任裁判')
    expect(await readDesk()).toBeNull()
    await desk.getByLabel('裁判使用者 ID').fill(user.id)
    await desk.getByRole('button', { name: '指定裁判' }).click()
    await expect(desk).toContainText('由指定裁判執法')
    expect((await page.request.post(reviewPath, { data: { preview } })).status()).toBe(403)
    expect((await other.request.post(reviewPath, { data: { preview } })).status()).toBe(404)
    expect(await readDesk()).toMatchObject({ competitionId, refereeIds: [user.id] })
    const referee = await other.newPage()
    await gotoAppRoute(referee, path)
    await expect(referee.getByRole('region', { name: '裁判席' })).toContainText('目前沒有可執法的交手')
    await expect(referee.getByRole('button', { name: '指定裁判' })).toHaveCount(0)
    await desk.getByRole('button', { name: '撤銷指定' }).click()
    await expect(desk).toContainText('由你擔任裁判')
    expect(await readDesk()).toBeNull()
    await referee.getByRole('button', { name: '更新裁判席' }).click()
    await expect(referee.getByRole('region', { name: '裁判席' })).toHaveCount(0)
  } finally {
    await other.close()
  }
})
