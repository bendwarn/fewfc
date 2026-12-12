import { mountSuspended, mockNuxtImport } from '@nuxt/test-utils/runtime'
import { flushPromises } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import CompetitionReview from '~/components/CompetitionReview.vue'

const api = vi.hoisted(() => vi.fn())
mockNuxtImport('$fetch', () => api)
const path = '/api/competitions/cup/reviews'
const match = { stageId: '初賽', matchId: '初賽-1', teams: ['甲隊', '乙隊'], gameNumber: null,
  result: { type: 'win', winnerId: '甲隊', loserId: '乙隊', winnerGames: 1, loserGames: 0 } }
const desk = { competitionId: 'cup', revision: 9, choices: [match], organizer: true, announcements: [], history: [] }
const before = { stageId: '決賽', seeds: [{ seed: 3, teamId: '甲隊' }],
  pairs: [{ matchId: '決賽-1', teams: ['甲隊', '丙隊'], started: false }] }
const input = { ...match, reason: '查核', action: { type: 'correct', replacement: {
  ...match.result, winnerId: '乙隊', loserId: '甲隊',
} } }
const preview = { ...input, previewId: 'a'.repeat(64), needsDecision: false,
  impacts: [{ before, after: { ...before, seeds: [{ seed: 3, teamId: '乙隊' }] } }] }
let cleanup: () => void
async function mount(data: unknown) {
  api.mockResolvedValueOnce(data)
  const view = await mountSuspended(CompetitionReview, { props: { competitionId: 'cup' } })
  cleanup = () => view.unmount()
  await flushPromises()
  return view
}
afterEach(() => { cleanup?.(); api.mockReset() })

it('更正顯示跨階段種子與配對，未知 ACK 重送同一命令，撤銷後要求主辦另訂時間', async () => {
  const view = await mount(desk)
  await view.get('select').setValue(match.matchId)
  await view.findAll('select')[2]!.setValue('乙隊')
  await view.get('input[maxlength]').setValue('查核')
  api.mockResolvedValueOnce(preview)
  await view.get('form').trigger('submit')
  await flushPromises()
  expect(api.mock.calls[1]![1].body.preview.action).toEqual(input.action)
  expect(view.text()).toContain('決賽-1')
  expect(view.text()).toContain('種子 3　乙隊')
  api.mockRejectedValueOnce(new Error('斷線'))
  await view.get('.primary-button').trigger('click')
  await flushPromises()
  const command = api.mock.calls[2]![1].body.apply
  expect(command.previewId).toBe(preview.previewId)
  const start = Date.now() + 900_000
  api.mockResolvedValueOnce({ status: 'applied' }).mockResolvedValueOnce({ ...desk, choices: [],
    announcements: [{ stageId: '決賽', roundNumber: 1, oldStartMs: start }] })
  await view.get('.secondary-button').trigger('click')
  await flushPromises()
  expect(api.mock.calls[3]![1].body.apply).toEqual(command)
  expect(view.text()).toContain('需重新公告')
  await view.get('input').setValue('2039-01-01T00:00')
  api.mockResolvedValueOnce({}).mockResolvedValueOnce(desk)
  await view.get('form').trigger('submit')
  await flushPromises()
  expect(api.mock.calls[5]![0]).toBe('/api/competitions/cup/stages/' + encodeURIComponent('決賽') + '/rounds/1/publication')
  expect(api.mock.calls[5]![1].body.expectedRevision).toBe(9)
})

it('重賽綁定原局且修改理由清除預覽，過期不建立替代局', async () => {
  const view = await mount({ ...desk, choices: [{ ...match, result: null, gameNumber: 2 }] })
  await view.get('select').setValue(match.matchId)
  expect(view.text()).toContain('保留原先後手並重置時計')
  const result = { ...preview, action: { type: 'rematch' }, game: { gameNumber: 2 }, impacts: [] }
  await view.get('input').setValue('故障')
  api.mockResolvedValueOnce(result)
  await view.get('form').trigger('submit')
  await flushPromises()
  expect(view.text()).toContain('確認第 2 局重賽')
  await view.get('input').setValue('斷線')
  expect(view.find('.primary-button').exists()).toBe(false)
  api.mockResolvedValueOnce(result)
  await view.get('form').trigger('submit')
  await flushPromises()
  api.mockRejectedValueOnce({ statusCode: 409 })
  await view.get('.primary-button').trigger('click')
  await flushPromises()
  expect(api.mock.calls[3]![1].body.apply.action).toEqual({ type: 'rematch' })
  expect(view.find('[role="alert"]').exists()).toBe(true)
  expect(view.emitted('changed')).toBeUndefined()
})

it('已開打的更正保留原賽程並先要求暫停，不能當成已撤銷', async () => {
  const view = await mount({ ...desk, history: [{ ...preview, commandId: 'held', status: 'needsDecision',
    actorUserId: 'owner', trustedTimeMs: 10, previous: match.result }] })
  expect(view.text()).toContain('待處置')
  expect(view.text()).toContain('請先在裁判席暫停')
  expect(view.text()).not.toContain('舊房已撤銷')
  api.mockRejectedValueOnce({ statusCode: 409 })
  await view.get('article button').trigger('click')
  await flushPromises()
  expect(api.mock.calls[1]![0]).toBe(path)
  expect(api.mock.calls[1]![1].body).toEqual({ retain: 'held' })
  expect(view.text()).toContain('待處置')
})

it('公開賽後更正僅能查詢原判、改判、操作者與理由', async () => {
  const view = await mount({ ...desk, completed: true, choices: [], organizer: false,
    history: [{ ...preview, previous: match.result, commandId: 'closed', status: 'applied',
      actorUserId: '裁判甲', trustedTimeMs: 10 }] })
  expect(view.text()).toContain('甲隊 勝 1 比 0 → 乙隊 勝 1 比 0')
  expect(view.text()).toContain('裁判甲')
  expect(view.text()).toContain('查核')
  expect(view.find('form').exists()).toBe(false)
})
