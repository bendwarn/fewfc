import { defineEventHandler, getRouterParam, setResponseHeader } from 'h3'
import { optionalSession } from '../../../utils/auth'
import { normalizeCompetitionMatchClockPathId } from '../../../utils/competition-match-clock'
import { callCompetitionRoomExact } from '../../../utils/competition-room'
import type { ReviewDesk } from '../../../../shared/competition-review'

export default defineEventHandler(async event => {
  const session = await optionalSession(event)
  const id = normalizeCompetitionMatchClockPathId(getRouterParam(event, 'id', { decode: true }))
  setResponseHeader(event, 'cache-control', 'private, no-store')
  return callCompetitionRoomExact<ReviewDesk>(event, id, room => room.readReviews(id, session?.user.id ?? null))
})
