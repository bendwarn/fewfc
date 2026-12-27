<script setup lang="ts">
import SplitEarthFormationChoice from '../../app/components/SplitEarthFormationChoice.vue'

defineArt(SplitEarthFormationChoice)

type Props = InstanceType<typeof SplitEarthFormationChoice>['$props']

const base = {
  groups: [
    { ruleModuleId: null, formations: [{ id: 'fire-attack', name: '烈焰陣' }, { id: 'water-mirror', name: '水鏡陣' }] },
    { ruleModuleId: 'spirit', formations: [{ id: 'spirit-gate', name: '靈門陣' }] },
  ],
  disabled: false,
} satisfies Props
const disabledProps = { ...base, disabled: true } satisfies Props
</script>

<art title="分土成陣選擇" category="對局">
  <variant name="select-formation" default>
    <SplitEarthFormationChoice v-bind="base" />
  </variant>
  <variant name="disabled">
    <SplitEarthFormationChoice v-bind="disabledProps" />
  </variant>
</art>
