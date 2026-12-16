import preview from '../../.storybook/preview'
import CompetitionTournamentManagement from '~/components/CompetitionTournamentManagement.vue'

const meta = preview.meta({
  title: '競賽/賽程設定',
  component: CompetitionTournamentManagement,
  tags: ['autodocs'],
  args: {
    competitionId: 'cup-demo',
    sessionUserId: null,
    registration: null,
    contextReady: false,
    busy: false,
  },
})

export const ContextLoading = meta.story()
