import { defineEventHandler, getRouterParam } from 'h3'
import { requireSession } from '../../../utils/auth'
import { normalizeCompetitionMatchClockPathId } from '../../../utils/competition-match-clock'
import { readRefereeDesk } from '../../../utils/competition-room'

export default defineEventHandler(async event => {
  const session = await requireSession(event)
  const competitionId = normalizeCompetitionMatchClockPathId(getRouterParam(event, 'id', { decode: true }))
  return { desk: await readRefereeDesk(event, competitionId, session.user.id) }
})
