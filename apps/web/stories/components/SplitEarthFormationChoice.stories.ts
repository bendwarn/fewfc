import preview from '../../.storybook/preview'
import SplitEarthFormationChoice from '~/components/SplitEarthFormationChoice.vue'

const meta = preview.meta({
  title: '對局/分土成陣選擇',
  component: SplitEarthFormationChoice,
  tags: ['autodocs'],
  args: {
    groups: [
      { ruleModuleId: null, formations: [{ id: 'fire-attack', name: '烈焰陣' }, { id: 'water-mirror', name: '水鏡陣' }] },
      { ruleModuleId: 'spirit', formations: [{ id: 'spirit-gate', name: '靈門陣' }] },
    ],
    disabled: false,
  },
})

export const SelectFormation = meta.story()
export const Disabled = meta.story({ args: { disabled: true } })
