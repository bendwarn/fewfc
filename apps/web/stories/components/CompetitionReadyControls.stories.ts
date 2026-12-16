import preview from '../../.storybook/preview'
import CompetitionReadyControls from '~/components/CompetitionReadyControls.vue'

const meta = preview.meta({
  title: '競賽/準備控制',
  component: CompetitionReadyControls,
  tags: ['autodocs'],
  args: {
    submitReady: async (ready: boolean) => ({ ready }),
    gameId: 'game-demo',
    mode: { kind: 'ordinary' },
    sessionUserId: null,
    roomStatus: 'Waiting',
    memberUserId: null,
    memberReady: false,
    memberConnected: false,
    socketConnected: false,
    loading: false,
  },
})

export const OrdinaryGame = meta.story()
export const InvalidCompetitionContext = meta.story({ args: { mode: { kind: 'invalid' } } })
