<script setup lang="ts">
import CardChoiceMatrix from '../../app/components/CardChoiceMatrix.vue'
import { exampleCards } from '../fixtures/components'

defineArt(CardChoiceMatrix)

type Props = InstanceType<typeof CardChoiceMatrix>['$props']

const base = {
  cards: exampleCards,
  label: '選擇卡牌',
  caption: '從手牌中選擇一張牌。',
  actionLabel: '選擇',
  maximum: 1,
} satisfies Props
const multiSelectProps = { ...base, mode: 'toggle', maximum: 2, selectedCards: [1] } satisfies Props
const readOnlyProps = { ...base, readonly: true, selectedCards: [1] } satisfies Props
</script>

<art title="卡牌組合選擇" category="對局">
  <variant name="single-card" default>
    <CardChoiceMatrix v-bind="base" />
  </variant>
  <variant name="multi-select">
    <CardChoiceMatrix v-bind="multiSelectProps" />
  </variant>
  <variant name="read-only">
    <CardChoiceMatrix v-bind="readOnlyProps" />
  </variant>
</art>
