import preview from '../../.storybook/preview'
import CompetitionParticipantGameEntry from '~/components/CompetitionParticipantGameEntry.vue'

const meta = preview.meta({
  title: '競賽/參賽者對局入口',
  component: CompetitionParticipantGameEntry,
  tags: ['autodocs'],
  args: {
    competitionId: 'cup-demo',
    matchId: '',
    sessionUserId: null,
    participantTeamId: null,
    enabled: false,
    editable: false,
  },
})

export const SignInRequired = meta.story()
export const OrganizerEntry = meta.story({ args: { editable: true } })
