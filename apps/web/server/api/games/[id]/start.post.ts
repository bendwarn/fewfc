export default defineEventHandler(async (event) => {
  const session = await requireSession(event)
  const gameId = getRouterParam(event, 'id')

  if (!gameId) {
    throw createError({
      statusCode: 400,
      statusMessage: 'Missing game id.',
    })
  }

  const input = await readBody<{ fillWithComputers?: unknown } | undefined>(event)
  if (input?.fillWithComputers !== undefined && typeof input.fillWithComputers !== 'boolean') {
    throw createError({ statusCode: 400, statusMessage: '補位選項無效。' })
  }
  const { deck } = await effectiveDeckForUser(event, session.user.id)
  const response = await callGameRoom(event, gameId, {
    type: 'startGame',
    actorUserId: session.user.id,
    deckList: deck,
    fillWithComputers: input?.fillWithComputers === true,
  })

  await updatePublicRoom(event, response)

  return response
})
