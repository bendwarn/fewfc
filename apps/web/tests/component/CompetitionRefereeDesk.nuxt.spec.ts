import { mountSuspended, mockNuxtImport } from '@nuxt/test-utils/runtime'
import { flushPromises } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import CompetitionRefereeDesk from '~/components/CompetitionRefereeDesk.vue'

const fetchMock = vi.hoisted(() => vi.fn())
mockNuxtImport('$fetch', () => fetchMock)
const scope = { competitionId: 'cup', organizerId: 'owner', busy: false }
const path = '/api/competitions/cup/matches/m1'
const result = { type: 'forfeit', winnerId: 'blue', loserId: 'red' }
const game = { gameId: 'g1', gameNumber: 1 }

function response(paused = false, refereeIds: string[] = [], confirmed = paused) {
  const matches = [{ matchId: 'm1', ...game, matchRevision: paused ? 5 : 4,
    teams: ['red', 'blue'], pauseConfirmed: confirmed }]
  return { desk: { competitionId: 'cup', organizerId: 'owner', refereeIds, revision: 9, matches, history: [] } }
}

function clock(paused = false) {
  const window = { type: 'action', team: 'red', turn: 1 }
  const teams = ['red', 'blue'].map(team => ({
    team, mainTimeRemainingMs: 901, byoyomiTimeRemainingMs: 1000, byoyomiActive: false,
  }))
  return {
    competitionId: 'cup', matchId: 'm1', game, matchStatus: 'open', matchRevision: paused ? 5 : 4,
    clock: { sampledAtMs: 10_000, teams, running: paused ? null : window, paused: paused ? window : null,
      awaitingAuthority: false },
  }
}

let cleanup: () => void
async function mountDesk(sessionUserId = 'owner') {
  const wrapper = await mountSuspended(CompetitionRefereeDesk, { props: { ...scope, sessionUserId } })
  cleanup = () => wrapper.unmount()
  await flushPromises()
  return wrapper
}

beforeEach(() => { fetchMock.mockReset() })
afterEach(() => { cleanup?.() })

it('權限由伺服器提供，玩家沒有裁判席，指定他人後主辦只可管理名單', async () => {
  fetchMock.mockResolvedValueOnce({ desk: null })
  const player = await mountDesk('player')
  expect(player.find('section').exists()).toBe(false)
  player.unmount()
  const assigned = response(false, ['ref'])
  assigned.desk.matches = []
  fetchMock.mockResolvedValueOnce(assigned)
  const owner = await mountDesk()
  expect(owner.text()).toContain('撤銷指定')
  expect(owner.text()).not.toContain('暫停時計')
  fetchMock.mockResolvedValueOnce({ competitionId: 'cup', targetUserId: 'ref', active: false, revision: 10 })
  await owner.get('.block button').trigger('click')
  await flushPromises()
  expect(fetchMock).toHaveBeenLastCalledWith('/api/competitions/cup/referees/ref',
    expect.objectContaining({ method: 'DELETE', body: { commandId: expect.any(String), expectedRevision: 9 } }))
  expect(owner.emitted('changed')).toHaveLength(1)
})

it('預設主辦可以指定他人，使用賽事版本', async () => {
  fetchMock.mockResolvedValueOnce(response()).mockResolvedValueOnce(clock())
  const owner = await mountDesk()
  expect(owner.text()).toContain('由你擔任裁判')
  await owner.get('form input').setValue('ref')
  fetchMock.mockResolvedValueOnce({ competitionId: 'cup', targetUserId: 'ref', active: true, revision: 10 })
  await owner.get('form').trigger('submit')
  await flushPromises()
  expect(fetchMock).toHaveBeenLastCalledWith('/api/competitions/cup/referees',
    expect.objectContaining({ method: 'POST', body: { commandId: expect.any(String), targetUserId: 'ref', expectedRevision: 9 } }))
  expect(owner.emitted('changed')).toHaveLength(1)
})

it('指定裁判暫停與恢復共用權威取樣，等待房間確認時不能恢復或判棄權', async () => {
  fetchMock.mockResolvedValueOnce(response(false, ['ref'])).mockResolvedValueOnce(clock())
  const wrapper = await mountDesk('ref')
  expect(wrapper.find('form').exists()).toBe(false)
  expect(wrapper.text()).toContain('0.901 秒')
  expect(wrapper.find('fieldset').exists()).toBe(false)
  expect(wrapper.get('.primary-button').attributes('disabled')).toBeDefined()
  await wrapper.get('input').setValue('斷線')
  fetchMock.mockImplementationOnce(async (_, options) => ({
    competitionId: 'cup', matchId: 'm1', commandId: options.body.commandId, matchRevision: 5, action: 'pause',
  })).mockResolvedValueOnce(response(true, ['ref'], false)).mockResolvedValueOnce(clock(true))
  await wrapper.get('.primary-button').trigger('click')
  await flushPromises()
  expect(fetchMock.mock.calls[2]?.[0]).toBe(path + '/clock-control')
  expect(fetchMock.mock.calls[2]?.[1].body).toEqual({ action: 'pause', commandId: expect.any(String),
    expectedMatchRevision: 4, reason: '斷線' })
  expect(wrapper.text()).toContain('等候遊戲房確認')
  expect(wrapper.emitted('clockChanged')).toBeUndefined()
  await wrapper.get('input').setValue('完成')
  expect(wrapper.get('.primary-button').attributes('disabled')).toBeDefined()
  expect(wrapper.find('fieldset').exists()).toBe(false)
  fetchMock.mockResolvedValueOnce(response(true, ['ref'])).mockResolvedValueOnce(clock(true))
  await wrapper.get('header button').trigger('click')
  await flushPromises()
  expect(wrapper.get('.primary-button').text()).toBe('恢復時計')
  expect(wrapper.emitted('clockChanged')).toHaveLength(1)
  expect(wrapper.text()).toContain('0.901 秒')
  const next = response(false, ['ref'])
  next.desk.matches[0]!.matchRevision = 6
  fetchMock.mockImplementationOnce(async (_, options) => ({
    competitionId: 'cup', matchId: 'm1', commandId: options.body.commandId, matchRevision: 6, action: 'resume',
  })).mockResolvedValueOnce(next).mockResolvedValueOnce({ ...clock(), matchRevision: 6 })
  await wrapper.get('.primary-button').trigger('click')
  await flushPromises()
  expect(fetchMock.mock.calls[7]?.[1].body).toMatchObject({ action: 'resume', expectedMatchRevision: 5 })
  expect(wrapper.get('.primary-button').text()).toBe('暫停時計')
  expect(wrapper.emitted('clockChanged')).toHaveLength(2)
})

it('判棄權需理由、選隊與確認，未知結果沿用原命令，收到一致收據才刷新賽程', async () => {
  fetchMock.mockResolvedValueOnce(response(true, ['ref'])).mockResolvedValueOnce(clock(true))
  const wrapper = await mountDesk('ref')
  await wrapper.get('input').setValue('申請棄權')
  await wrapper.get('fieldset select').setValue('red')
  expect(wrapper.get('fieldset button').attributes('disabled')).toBeDefined()
  await wrapper.get('input[type=checkbox]').setValue(true)
  fetchMock.mockRejectedValueOnce({ statusCode: 503 })
  await wrapper.get('fieldset button').trigger('click')
  await flushPromises()
  expect(wrapper.emitted('changed')).toBeUndefined()
  expect(fetchMock.mock.calls[2]?.[0]).toBe(path + '/forfeit')
  const body = fetchMock.mock.calls[2]?.[1].body
  expect(body).toEqual({ commandId: expect.any(String), expectedMatchRevision: 5, loserId: 'red', reason: '申請棄權' })
  fetchMock.mockResolvedValueOnce({ competitionId: 'cup', matchId: 'm1', commandId: body.commandId,
    matchRevision: 6, idempotent: true, result })
  await wrapper.get('section > button').trigger('click')
  await flushPromises()
  expect(fetchMock.mock.calls[3]?.[1].body).toEqual(body)
  expect(wrapper.emitted('changed')).toHaveLength(1)
})
