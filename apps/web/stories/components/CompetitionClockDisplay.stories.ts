import preview from '../../.storybook/preview'
import CompetitionClockDisplay from '~/components/CompetitionClockDisplay.vue'

const meta = preview.meta({
  title: '競賽/對局時計',
  component: CompetitionClockDisplay,
  tags: ['autodocs'],
  args: {
    readClock: async () => { throw new Error('此情境不應查詢時計') },
    mode: { kind: 'ordinary' },
    gameId: 'game-demo',
    roomGameId: null,
    sessionUserId: null,
    memberUserId: null,
  },
})

export const OrdinaryGame = meta.story()
export const SignInRequired = meta.story({ args: { mode: { kind: 'competition', context: { competitionId: 'cup-demo', matchId: 'match-demo', gameNumber: 1 } }, roomGameId: 'game-demo' } })
