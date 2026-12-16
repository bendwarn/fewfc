import preview from '../../.storybook/preview'
import CompetitionRoundPublication from '~/components/CompetitionRoundPublication.vue'

const meta = preview.meta({
  title: '競賽/輪次公告',
  component: CompetitionRoundPublication,
  tags: ['autodocs'],
  args: {
    competitionId: 'cup-demo',
    sessionUserId: null,
    registration: null,
    contextReady: false,
  },
})

export const ContextLoading = meta.story()
