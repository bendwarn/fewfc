<script setup lang="ts">
import CompetitionTournamentView from '../../app/components/CompetitionTournamentView.vue'
import TournamentPreview from './TournamentPreview.vue'
import type { TournamentCompletionScenario } from '../fixtures/tournament-preview'
import { within } from '@testing-library/dom'

defineArt(CompetitionTournamentView)

const base = {
  competitionId: 'cup-demo',
  sessionIdentity: null,
  contextRevision: null,
  contextReady: false,
  registrationLocked: false,
  participantTeamId: null,
  participantIsCaptain: false,
  participantEntryEnabled: false,
} satisfies InstanceType<typeof CompetitionTournamentView>['$props']

function checkTournament(scenario: TournamentCompletionScenario): MuseaPlay {
  const expected = {
    pending: '賽果：尚無賽果',
    rankingTie: '同分順序待裁決',
    singleFinal: '決賽雙負，冠軍空缺',
    singleBronze: '季軍賽雙負，第三名與第四名空缺',
    singleSemifinal: '半決賽雙負後，唯一勝者輪空取得冠軍；正常敗者輪空取得季軍，亞軍空缺',
    doubleFinal: '總決賽雙負，冠軍與亞軍空缺；保留已決出的季軍',
    doubleReset: '重置賽雙負，冠軍與亞軍空缺；保留已決出的季軍',
    zeroAndOne: '階段已取消',
    laterActive: '決賽雙負，冠軍空缺',
  }[scenario]
  return async ({ canvasElement, expect }) => {
    const canvas = within(canvasElement)
    expect(await canvas.findByText(expected)).toBeVisible()
    if (scenario === 'pending') expect(canvas.getAllByText('排名未確定').length).toBe(2)
    if (scenario === 'singleSemifinal') expect(canvas.getByText('第 4 名因雙負空缺')).toBeVisible()
    if (scenario === 'singleFinal' || scenario === 'doubleFinal' || scenario === 'doubleReset') {
      expect(canvas.getByText('第 3 名')).toBeVisible()
      expect(canvas.queryByText('排名未確定')).not.toBeInTheDocument()
    }
    if (scenario === 'laterActive') {
      expect(canvas.getAllByText('排名未確定').length).toBe(2)
      expect(canvas.queryByText('本場賽事已完成')).not.toBeInTheDocument()
    }
  }
}
const checkPending = definePlay(checkTournament('pending'))
const checkRankingTie = definePlay(checkTournament('rankingTie'))
const checkSingleFinalVacancy = definePlay(checkTournament('singleFinal'))
const checkSingleBronzeVacancy = definePlay(checkTournament('singleBronze'))
const checkSingleSemifinalVacancy = definePlay(checkTournament('singleSemifinal'))
const checkDoubleFinalVacancy = definePlay(checkTournament('doubleFinal'))
const checkDoubleResetVacancy = definePlay(checkTournament('doubleReset'))
const checkZeroAndOneTeam = definePlay(checkTournament('zeroAndOne'))
const checkSettledThenActive = definePlay(checkTournament('laterActive'))
</script>

<art title="目前賽程" category="競賽" tags="tournament-completion">
  <variant name="context-loading" default>
    <CompetitionTournamentView v-bind="base" />
  </variant>
  <variant name="pending" :play="checkPending">
    <TournamentPreview scenario="pending" />
  </variant>
  <variant name="ranking-tie" :play="checkRankingTie">
    <TournamentPreview scenario="rankingTie" />
  </variant>
  <variant name="single-final-vacancy" :play="checkSingleFinalVacancy">
    <TournamentPreview scenario="singleFinal" />
  </variant>
  <variant name="single-bronze-vacancy" :play="checkSingleBronzeVacancy">
    <TournamentPreview scenario="singleBronze" />
  </variant>
  <variant name="single-semifinal-vacancy" :play="checkSingleSemifinalVacancy">
    <TournamentPreview scenario="singleSemifinal" />
  </variant>
  <variant name="double-final-vacancy" :play="checkDoubleFinalVacancy">
    <TournamentPreview scenario="doubleFinal" />
  </variant>
  <variant name="double-reset-vacancy" :play="checkDoubleResetVacancy">
    <TournamentPreview scenario="doubleReset" />
  </variant>
  <variant name="zero-and-one-team" :play="checkZeroAndOneTeam">
    <TournamentPreview scenario="zeroAndOne" />
  </variant>
  <variant name="settled-then-active" :play="checkSettledThenActive">
    <TournamentPreview scenario="laterActive" />
  </variant>
  <variant name="single-final-vacancy-dark" :play="checkSingleFinalVacancy">
    <TournamentPreview scenario="singleFinal" dark />
  </variant>
  <variant name="double-reset-vacancy-dark" :play="checkDoubleResetVacancy">
    <TournamentPreview scenario="doubleReset" dark />
  </variant>
</art>
