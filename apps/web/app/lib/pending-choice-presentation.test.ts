import { expect, test } from 'bun:test'
import type { PendingChoicePresentation } from '../types/fewfc'
import { pendingDrawStatus, presentPendingChoice } from './pending-choice-presentation'

test('presents every Pending Choice by its semantic resolution instead of internal ID', () => {
  const cases: PendingChoicePresentation[] = [
    { type: 'turnDrawDiscard' },
    { type: 'holyWind' },
    { type: 'chaos' },
    { type: 'revelation' },
    { type: 'azureCloudStep' },
    { type: 'clearWind' },
    { type: 'clearWindTenThousandMiles' },
    { type: 'mirrorResonance' },
    { type: 'myriadResonance' },
    { type: 'thousandResonance' },
    { type: 'echoRingingMetalDeckCard' },
    ...(['ringingMetal', 'fallingWood', 'flowingWater', 'warFire', 'splitEarth'] as const)
      .map(melody => ({ type: 'echoCost' as const, melody })),
    { type: 'echoSplitEarthFormation' },
    { type: 'echoPureFirePlayer' },
    { type: 'echoPlantEarthMelody' },
    { type: 'earthRendingEnvironment' },
    { type: 'earthRendingCard' },
    { type: 'metamorphosis' },
    { type: 'centralSpiritArrayCard' },
    { type: 'southSpiritArrayElement' },
    { type: 'dragonSearchDeckCard' },
    { type: 'sealCard' },
    { type: 'unclassified' },
  ]

  expect(cases.length).toBe(27)
  for (const presentation of cases) {
    const label = presentPendingChoice(presentation)
    expect(label.length > 0).toBeTruthy()
    expect(label).not.toMatch(/echo:|jianghu:|confluence:|tribulation:/)
  }

  expect(presentPendingChoice({ type: 'clearWind' })).toBe('晴風：選擇此牌則放回牌堆最上方')
  expect(presentPendingChoice({ type: 'clearWindTenThousandMiles' })).toBe('晴風萬里：選擇要保留的牌')
  expect(presentPendingChoice({ type: 'chaos' })).toBe('混沌：選擇手牌放回牌堆最上方')
})

test('旁觀者只看到技能選牌狀態，放回牌堆的提示留給選牌者', () => {
  const choice = { visibility: 'hidden', player: 'bob' } as const
  expect(pendingDrawStatus({ ...choice, reason: { type: 'revelation' } })).toBe('啟示選牌中')
  expect(pendingDrawStatus({ ...choice, reason: { type: 'azureCloudStep' } })).toBe('青雲步選牌中')
  expect(pendingDrawStatus({ ...choice, reason: { type: 'clearWindTenThousandMiles' } })).toBe('晴風萬里選牌中')
  expect(pendingDrawStatus({ ...choice, reason: { type: 'chaos' } })).toBeUndefined()
  expect(presentPendingChoice({ type: 'azureCloudStep' })).toBe('青雲步：選擇一張抽到的牌放回牌堆頂')
})
