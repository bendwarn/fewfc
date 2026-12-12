import { createError, defineEventHandler, getRouterParam, readBody } from 'h3'
import { requireSession } from '../../../../utils/auth'
import {
  buildRefereeCommand,
  buildRefereeRequest,
  callCompetitionRoom,
} from '../../../../utils/competition-room'

export default defineEventHandler(async (event) => {
  const session = await requireSession(event)
  const competitionId = getRouterParam(event, 'id', { decode: true })
  const targetUserId = getRouterParam(event, 'userId', { decode: true })
  if (!competitionId?.trim() || !targetUserId?.trim()) {
    throw createError({ statusCode: 400, statusMessage: '缺少賽事或使用者識別碼。', data: { code: 'invalidRequest' } })
  }

  // Nitro 的 Cloudflare adapter 只轉送 POST、PUT、PATCH 的 body。DELETE 從原請求取得版本與命令 ID。
  const original = (event.context as { _platform?: { cloudflare?: { request?: Request } } })
    ._platform?.cloudflare?.request
  const body = original
    ? await original.json().catch(() => { throw createError({ statusCode: 400, message: '撤銷裁判要求格式不正確。' }) })
    : await readBody<unknown>(event)
  const command = buildRefereeCommand(body, targetUserId)
  return await callCompetitionRoom(event, competitionId, room => room.revokeReferee(
    buildRefereeRequest(competitionId, session.user.id, command),
  ))
})
