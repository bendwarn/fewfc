import { createApp, createError, createRouter, eventHandler, toWebHandler } from 'h3'
import { expect, mock, test } from 'bun:test'
import type { CompetitionForfeitRequest, CompetitionRoomReadRequest } from '../../../../../../shared/competition-room'

mock.module('../../../../../utils/auth', () => ({
  requireSession: async (event: { headers: Headers }) => {
    const id = event.headers.get('x-test-session')
    if (!id) throw createError({ statusCode: 401 })
    return { user: { id } }
  },
}))

const { default: submit } = await import('./forfeit.post')
const { default: read } = await import('../../referees.get')
const command = { commandId: 'abc', expectedMatchRevision: 4, reason: ' 申請棄權 ', loserId: 'red' }

function fixture(extra: Record<string, unknown> = {}) {
  const receipts: CompetitionForfeitRequest[] = []
  const queries: CompetitionRoomReadRequest[] = []
  const app = createApp()
  app.use(eventHandler(event => {
    event.context._platform = { cloudflare: { env: {
      APP_ENV: 'development',
      COMPETITION_ROOM: {
        idFromName: (id: string) => id,
        get: () => ({
          readRefereeDesk: async (request: CompetitionRoomReadRequest) => {
            queries.push(request)
            return { ok: true, value: { competitionId: 'cup', organizerId: 'owner', revision: 5,
              refereeIds: ['ref'], matches: [], history: [], ...extra } }
          },
          forfeitMatch: async (request: CompetitionForfeitRequest) => {
            receipts.push(request)
            return { ok: true, value: { competitionId: 'cup', matchId: 'stage-online-g0-r1-m1', commandId: 'abc',
              matchRevision: 5, idempotent: false, result: { type: 'forfeit', winnerId: 'blue', loserId: 'red' }, ...extra } }
          },
        }),
      },
    } } }
  }))
  const router = createRouter()
  router.get('/api/competitions/:id/referees', read)
  router.post('/api/competitions/:id/matches/:matchId/forfeit', submit)
  app.use(router.handler)
  const handle = toWebHandler(app)
  return {
    receipts, queries,
    request: (body?: unknown, user = 'ref') => handle(new Request(
      'http://fewfc.test/api/competitions/cup/' + (body ? 'matches/stage-online-g0-r1-m1/forfeit' : 'referees'), {
        method: body ? 'POST' : 'GET', body: body ? JSON.stringify(body) : undefined,
        headers: { 'content-type': 'application/json', 'x-test-session': user },
      },
    )),
  }
}

test('P3-23 HTTP uses session, route and trusted time, rejects forged authority and invalid bodies', async () => {
  const { request, receipts, queries } = fixture()
  expect((await request(undefined, '')).status).toBe(401)
  expect((await request(command, '')).status).toBe(401)
  for (const patch of [{ winnerId: 'me' }, { callerUserId: 'owner' }, { trustedTimeMs: 2 },
    { reason: '  ' }, { loserId: '' }, { expectedMatchRevision: -1 }, { commandId: '' }]) {
    expect((await request({ ...command, ...patch })).status).toBe(400)
  }
  expect(receipts).toHaveLength(0)
  expect((await request()).status).toBe(200)
  expect(queries).toEqual([{ competitionId: 'cup', callerUserId: 'ref' }])
  const response = await request(command)
  expect(response.status).toBe(200)
  expect(await response.json()).toMatchObject({ result: { type: 'forfeit', winnerId: 'blue', loserId: 'red' } })
  expect(receipts).toEqual([{ ...command, competitionId: 'cup', callerUserId: 'ref', matchId: 'stage-online-g0-r1-m1',
    reason: '申請棄權', trustedTimeMs: expect.any(Number) }])
})

test('P3-23 HTTP rejects unbound or private referee RPC results', async () => {
  for (const extra of [{ competitionId: 'other' }, { private: 'hidden' }]) {
    const { request } = fixture(extra)
    expect((await request()).status).toBe(502)
    expect((await request(command)).status).toBe(502)
  }
})
