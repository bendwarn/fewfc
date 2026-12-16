import preview from '../../.storybook/preview'
import CompetitionPersonalDeckSubmission from '~/components/CompetitionPersonalDeckSubmission.vue'

const meta = preview.meta({
  title: '競賽/個人牌組提交',
  component: CompetitionPersonalDeckSubmission,
  tags: ['autodocs'],
  args: {
    currentUserId: null,
    activeTeam: null,
    lifecycle: 'draft',
    personalDecks: 'disabled',
    registrationDeadline: Date.UTC(2026, 10, 1),
    busy: false,
    pending: false,
    ownDeckSubmitted: false,
  },
})

export const NoActiveTeam = meta.story()
