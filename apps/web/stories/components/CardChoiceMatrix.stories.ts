import preview from '../../.storybook/preview'
import CardChoiceMatrix from '~/components/CardChoiceMatrix.vue'
import { exampleCards } from '../fixtures/components'

const meta = preview.meta({
  title: '對局/卡牌組合選擇',
  component: CardChoiceMatrix,
  tags: ['autodocs'],
  args: {
    cards: exampleCards,
    label: '選擇卡牌',
    caption: '從手牌中選擇一張牌。',
    actionLabel: '選擇',
    maximum: 1,
  },
})

export const SingleCard = meta.story()
export const MultiSelect = meta.story({ args: { mode: 'toggle', maximum: 2, selectedCards: [1] } })
export const ReadOnly = meta.story({ args: { readonly: true, selectedCards: [1] } })
