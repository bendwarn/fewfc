<script setup lang="ts">
import GameCard from '../../app/components/GameCard.vue'
import { exampleCards } from '../fixtures/components'

defineArt(GameCard)

type Props = InstanceType<typeof GameCard>['$props']

const base = { card: exampleCards[0], selectable: true, shortcut: '1' } satisfies Props
const selectedProps = { ...base, selected: true } satisfies Props
const hiddenProps = { ...base, card: null, hidden: true, selectable: false, shortcut: undefined } satisfies Props
</script>

<art title="卡牌" category="對局">
  <variant name="selectable" default>
    <GameCard v-bind="base" />
  </variant>
  <variant name="selected">
    <GameCard v-bind="selectedProps" />
  </variant>
  <variant name="hidden">
    <GameCard v-bind="hiddenProps" />
  </variant>
</art>
