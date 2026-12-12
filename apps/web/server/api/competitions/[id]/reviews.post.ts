import { createError, defineEventHandler, getRouterParam, readBody } from 'h3'
import { requireSession } from '../../../utils/auth'
import { normalizeCompetitionMatchClockPathId } from '../../../utils/competition-match-clock'
import { callCompetitionRoomExact, serverTrustedTime } from '../../../utils/competition-room'
import { isJsonObject } from '../../../../shared/competition'
import { validReview, type ReviewPreview, type ReviewRecord } from '../../../../shared/competition-review'

export default defineEventHandler(async event => {
  const session = await requireSession(event)
  const id = normalizeCompetitionMatchClockPathId(getRouterParam(event, 'id', { decode: true }))
  const body: unknown = await readBody(event)
  const scope = { competitionId: id, callerUserId: session.user.id, trustedTimeMs: serverTrustedTime() }
  if (isJsonObject(body) && Object.keys(body).length === 1) {
    const { preview, apply, retain } = body
    if (validReview(preview, false)) return callCompetitionRoomExact<ReviewPreview>(event, id, room => room.previewReview(scope, preview))
    if (validReview(apply, true)) return callCompetitionRoomExact<ReviewRecord>(event, id, room => room.applyReview(scope, apply))
    if (typeof retain === 'string' && retain.trim()) {
      return callCompetitionRoomExact<ReviewRecord>(event, id, room => room.retainSchedule(scope, retain))
    }
  }
  throw createError({ statusCode: 400, message: '請確認改判資料與理由。' })
})
