import preview from '../../.storybook/preview'
import GameCard from '~/components/GameCard.vue'
import { exampleCards } from '../fixtures/components'

const meta = preview.meta({
  title: '對局/卡牌',
  component: GameCard,
  tags: ['autodocs'],
  args: { card: exampleCards[0], selectable: true, shortcut: '1' },
})

export const Selectable = meta.story()
export const Selected = meta.story({ args: { selected: true } })
export const Hidden = meta.story({ args: { card: null, hidden: true, selectable: false, shortcut: undefined } })
