import type { RuleVersion } from '../../shared/utils/rule-versions'
import type { GameRoomAccess, GameRoomCapacity, GameRoomEntryResponse } from '../../shared/game-room'
import { isRoomTimeLimit } from '../../shared/game-timing'

function roomAccess(value: unknown): GameRoomAccess {
  return value === 'public' ? 'public' : 'private'
}

function roomCapacity(value: unknown): GameRoomCapacity {
  return value === 4 ? 4 : 2
}

function roomCode(): string {
  const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789'
  const bytes = new Uint8Array(7)
  crypto.getRandomValues(bytes)

  return [...bytes]
    .map((byte) => alphabet[byte % alphabet.length])
    .join('')
}

export default defineEventHandler(async (event) => {
  const session = await requireSession(event)
  const body = await readBody<{
    name?: string
    access?: unknown
    capacity?: unknown
    ruleVersion?: RuleVersion
    enabledRuleModules?: unknown
    operationTimeLimitSeconds?: unknown
  }>(event)
  const timeLimit = body.operationTimeLimitSeconds
  if (timeLimit !== undefined && !isRoomTimeLimit(timeLimit)) {
    throw createError({ statusCode: 400, statusMessage: '限時模式僅支援 30、60 或 120 秒。' })
  }
  const gameId = crypto.randomUUID()
  let enabledRuleModules: string[]
  try {
    enabledRuleModules = await resolveServerRuleModules(body.enabledRuleModules, body.ruleVersion)
  } catch {
    throw createError({ statusCode: 400, statusMessage: 'Invalid Rule Module configuration.' })
  }
  const invitation = {
    roomCode: roomCode(),
    inviteToken: crypto.randomUUID(),
  }
  const name = body.name?.trim() || `${session.user.name || '玩家'}的房間`
  const response = await callGameRoom(event, gameId, {
    type: 'createGame',
    gameId,
    actorUserId: session.user.id,
    actorName: session.user.name,
    access: roomAccess(body.access),
    capacity: roomCapacity(body.capacity),
    operationTimeLimitSeconds: timeLimit,
    name,
    ruleVersion: body.ruleVersion ?? '5.17',
    enabledRuleModules,
    invitation,
  })

  if (!response.metadata.members.some((member) => member.userId === session.user.id)) {
    throw createError({
      statusCode: 409,
      statusMessage: 'Room code collision. Create the room again.',
    })
  }

  await upsertPublicRoom(event, response, {
    name,
  })

  return { gameId: response.gameId } satisfies GameRoomEntryResponse
})
