<script setup lang="ts">
import BattlefieldDetailLayer from '../../app/components/BattlefieldDetailLayer.vue'

defineArt(BattlefieldDetailLayer)

type Props = InstanceType<typeof BattlefieldDetailLayer>['$props']

const base = {
  open: true,
  id: 'discard-detail',
  title: '目前棄牌 3 · 牌庫 24',
  kind: 'discard',
  anchor: { top: 150, right: 360, bottom: 190, left: 280 },
} satisfies Props
const closedProps = { ...base, open: false } satisfies Props
</script>

<art title="戰場詳情面板" category="對局">
  <variant name="discard-details" default>
    <BattlefieldDetailLayer v-bind="base"><ul><li>火 3</li><li>水 2</li><li>木 1</li></ul></BattlefieldDetailLayer>
  </variant>
  <variant name="closed">
    <BattlefieldDetailLayer v-bind="closedProps"><ul><li>火 3</li><li>水 2</li><li>木 1</li></ul></BattlefieldDetailLayer>
  </variant>
</art>
