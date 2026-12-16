import preview from '../../.storybook/preview'
import CompetitionRulingCorrection from '~/components/CompetitionRulingCorrection.vue'

const meta = preview.meta({
  title: '競賽/裁判更正',
  component: CompetitionRulingCorrection,
  tags: ['autodocs'],
  args: {
    competitionId: 'cup-demo',
    sessionUserId: null,
    contextReady: false,
    matchId: '',
  },
})

export const ContextLoading = meta.story()
