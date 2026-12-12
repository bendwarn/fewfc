import { defineEventHandler, getRouterParam, readBody } from 'h3'
import { requireSession } from '../../../../../utils/auth'
import { normalizeCompetitionMatchClockPathId } from '../../../../../utils/competition-match-clock'
import { buildForfeitRequest, serverTrustedTime, submitForfeit } from '../../../../../utils/competition-room'

export default defineEventHandler(async event => {
  const session = await requireSession(event)
  const competitionId = normalizeCompetitionMatchClockPathId(getRouterParam(event, 'id', { decode: true }))
  const matchId = normalizeCompetitionMatchClockPathId(getRouterParam(event, 'matchId', { decode: true }))
  const body = await readBody<unknown>(event)
  return await submitForfeit(event, buildForfeitRequest(competitionId, matchId, session.user.id, body, serverTrustedTime()))
})
